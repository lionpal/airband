// Where the core keeps his keys and the pairing links on Windows: each in a file of its own, sealed by the
// system for him alone on this computer (the Data Protection API, the way Windows keeps a user's secrets). A copy
// on another computer, or read as another user, opens nothing.
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed class DpapiVault(string folder) : Vault
{
    /// Mixed into every seal: what another program sealing for him with the same API cannot open by chance.
    static readonly byte[] Entropy = Encoding.UTF8.GetBytes("dev.airband.windows vault");

    string PathOf(SecretPlace place, string name)
    {
        // a name is the core's, but kept as a file name it is hashed: no character of it is the file system's problem
        var hash = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(name))).ToLowerInvariant();
        return System.IO.Path.Combine(folder, place == SecretPlace.Shared ? "shared" : "app", hash + ".sealed");
    }

    public SecretRead Read(SecretPlace place, string name)
    {
        var path = PathOf(place, name);
        if (!File.Exists(path)) return new SecretRead.Nothing();
        try
        {
            return Unseal(File.ReadAllBytes(path)) is { } bytes ? new SecretRead.Found(bytes) : new SecretRead.Failed(Marshal.GetLastWin32Error());
        }
        catch (IOException e) { return new SecretRead.Failed(e.HResult); }
        catch (UnauthorizedAccessException e) { return new SecretRead.Failed(e.HResult); }
    }

    public bool Write(SecretPlace place, string name, byte[] bytes)
    {
        var path = PathOf(place, name);
        if (Seal(bytes) is not { } sealedBytes) return false;
        try
        {
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
            // written beside it and moved over it: a write that fails leaves what was kept
            var next = path + ".new";
            File.WriteAllBytes(next, sealedBytes);
            File.Move(next, path, overwrite: true);
            return true;
        }
        catch (IOException) { return false; }
        catch (UnauthorizedAccessException) { return false; }
    }

    public bool Delete(SecretPlace place, string name)
    {
        var path = PathOf(place, name);
        try
        {
            File.Delete(path);
            return !File.Exists(path);
        }
        catch (IOException) { return false; }
        catch (UnauthorizedAccessException) { return false; }
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Blob
    {
        public int Size;
        public IntPtr Data;
    }
    const int UiForbidden = 0x1;

    [DllImport("crypt32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool CryptProtectData(ref Blob dataIn, string? description, ref Blob entropy, IntPtr reserved, IntPtr prompt, int flags, out Blob dataOut);
    [DllImport("crypt32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool CryptUnprotectData(ref Blob dataIn, IntPtr description, ref Blob entropy, IntPtr reserved, IntPtr prompt, int flags, out Blob dataOut);
    [DllImport("kernel32.dll")]
    static extern IntPtr LocalFree(IntPtr mem);

    static byte[]? Seal(byte[] plain) => Through(plain, seal: true);
    static byte[]? Unseal(byte[] sealedBytes) => Through(sealedBytes, seal: false);

    static byte[]? Through(byte[] input, bool seal)
    {
        var inHandle = GCHandle.Alloc(input, GCHandleType.Pinned);
        var entropyHandle = GCHandle.Alloc(Entropy, GCHandleType.Pinned);
        try
        {
            var dataIn = new Blob { Size = input.Length, Data = inHandle.AddrOfPinnedObject() };
            var entropy = new Blob { Size = Entropy.Length, Data = entropyHandle.AddrOfPinnedObject() };
            Blob output;
            var ok = seal
                ? CryptProtectData(ref dataIn, "airband", ref entropy, IntPtr.Zero, IntPtr.Zero, UiForbidden, out output)
                : CryptUnprotectData(ref dataIn, IntPtr.Zero, ref entropy, IntPtr.Zero, IntPtr.Zero, UiForbidden, out output);
            if (!ok) return null;
            var result = new byte[output.Size];
            Marshal.Copy(output.Data, result, 0, output.Size);
            LocalFree(output.Data);
            return result;
        }
        finally
        {
            inHandle.Free();
            entropyHandle.Free();
        }
    }
}
