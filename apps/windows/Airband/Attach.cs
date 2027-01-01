// What he attaches, as Attach.swift and the tray's half of AttachPrepare.swift do on the Mac: each thing he picks,
// drops or pastes is in the tray at once, under the id the core gives it (`attach_later`), while it is made ready
// here; then handed to the core (`attach_made`, or `attach_unmade` with why). What goes with which message is the
// core's: the tray only shows its files, and lets go of them once the core no longer holds them (`view.held`).
using uniffi.airband_radio;

namespace Airband;

/// A photo, video or other file he has attached and not yet sent.
sealed class TrayItem
{
    public readonly Guid Key = Guid.NewGuid();
    public required int Number;
    public bool Video;
    /// Its small picture, a file of the app's own.
    public string? Thumb;
    /// A file sent as it is (a PDF, a zip): what it is called and how large it is. Nothing for a photo or video.
    public (string name, ulong bytes)? File;
    /// The app's own copy of a file he picked, kept until it is sent or taken off.
    public string? Copy;
    /// The file he picked, where it is, until the app has its own copy: kept so a copy that failed can be tried
    /// again. Never removed by the app: it is his.
    public string? Picked;
    /// The id the core gave it the moment he picked it: what he sends next takes it, ready or not. Nothing when
    /// the core could not take it (`Why` says why).
    public string? Attachment;
    /// The core has shown it in the tray: from then on, gone from its uploads means it went with a message.
    public bool Seen;
    /// Why it could not be made ready, in words for him.
    public string? Why;
    /// Which making-ready of it counts: each trim starts a new one, and only the newest is sent.
    public Guid Making = Guid.NewGuid();
    /// A video: the one he picked, kept until it is sent or taken off, so it can be trimmed again.
    public string? Source;
    /// The part of a video he kept, in seconds. Nothing means all of it.
    public (double start, double end)? Kept;
    /// The file made ready, until the core has it.
    public string? Made;

    public bool Failed => Why != null;
    /// Its copy could not be made, and a click tries again.
    public bool Retries => Picked != null && Failed;
}

sealed class Tray(Radio radio)
{
    public readonly List<TrayItem> Items = [];
    /// Gone with a message, their files kept while the core still holds them for it.
    readonly List<TrayItem> sent = [];
    /// The tray changed: draw it again.
    public event Action? Changed;

    int NextNumber => (Items.Count == 0 ? 0 : Items.Max(i => i.Number)) + 1;

    /// Everything attached has reached his computer.
    public bool Ready(DeskView view) => Items.Count > 0 && Items.All(i => view.Uploads.FirstOrDefault(u => u.Id == i.Attachment)?.State == UploadState.Ready);

    /// The core gives it its id at once, while it is made ready here: from now on it goes with whatever he sends
    /// next, ready or not.
    void Reserve(TrayItem item, string? re = null)
    {
        var focus = radio.View?.Focus;
        try { item.Attachment = radio.Desk.AttachLater(re, focus?.Room, focus?.Agent); }
        catch (uniffi.airband_radio.UniffiException e) { item.Why = Radio.Wrong(e, "It was not sent."); }
        // drawn now, so the tray shows it from the core's own list at once
        radio.Refresh();
    }

    TrayItem NewItem(bool video, (string, ulong)? file = null, string? picked = null, string? re = null)
    {
        var item = new TrayItem { Number = NextNumber, Video = video, File = file, Picked = picked };
        Items.Add(item);
        Reserve(item, re);
        Changed?.Invoke();
        return item;
    }

    /// He picked or dropped these files: as many as he can attach at once, each in the tray at once. One larger
    /// than his computer takes is refused with why before anything of it is copied. Each is copied into the app's
    /// own folder; a photo or a video then is made ready as one, and anything else is sent as it is, under its own
    /// name.
    public async void Files(IEnumerable<string> paths)
    {
        foreach (var path in paths.Take((int)Prepare.Rules.MostAtOnce))
        {
            var bytes = Prepare.Bytes(path);
            if (bytes is { } b && AirbandRadioMethods.AttachRefusal(b) is { } why)
            {
                radio.Show(why);
                continue;
            }
            var kind = await Prepare.Kind(path);
            var item = NewItem(kind == AttachKind.Video, kind == null ? (Path.GetFileName(path), bytes ?? 0) : null, path);
            Get(item, path, kind);
        }
    }

    /// A picture that is not a file of his: pasted, dragged from another program, or one from the chat. Made ready
    /// as a photo. `re`: the message it came from, whose computer it goes to unless the tray holds something for
    /// another already.
    public async void Picture(Func<Task<byte[]?>> read, string? re = null)
    {
        var item = NewItem(false, re: re);
        var data = await read();
        var made = data == null ? Made.Not(Radio.Composing.Unread) : await Task.Run(() => Prepare.Photo(data, item.Number));
        Prepared(item, made, null, item.Making);
    }

    /// One whose copy failed, tried again: back to making it ready, under a new id.
    public void GetAgain(TrayItem item)
    {
        if (!Items.Contains(item) || item.Picked is not { } path || !item.Failed) return;
        item.Why = null;
        item.Making = Guid.NewGuid();
        if (item.Attachment is { } old) radio.Desk.Detach(old);
        Reserve(item);
        Changed?.Invoke();
        Get(item, path, item.File != null ? null : item.Video ? AttachKind.Video : AttachKind.Photo);
    }

    /// A file he picked, copied into the app's own folder, then made ready and sent. One that could not be copied
    /// stays in the tray, to be tried again with a click.
    async void Get(TrayItem item, string path, AttachKind? kind)
    {
        var making = item.Making;
        var (copy, why) = await Prepare.Copy(path);
        if (!Items.Contains(item) || item.Making != making)
        {
            // taken off while it was copied: its copy goes
            Prepare.Remove(copy is null ? null : Path.GetDirectoryName(copy));
            return;
        }
        if (copy == null)
        {
            // not opened, or a cloud drive's that did not come down in time: a click tries again
            Prepared(item, Made.Not(why ?? Radio.Composing.NotOpened), null, making);
            return;
        }
        item.Copy = Path.GetDirectoryName(copy);
        item.Picked = null;
        if (kind == AttachKind.Photo && await Task.Run(() => System.IO.File.ReadAllBytesAsync(copy)) is { } data && await Task.Run(() => Prepare.Photo(data, item.Number)) is { Failed: false } photo)
        {
            Prepared(item, photo, null, making);
            return;
        }
        if (kind == AttachKind.Video && await Task.Run(() => Prepare.Video(copy, item.Number)) is { Failed: false } video)
        {
            Prepared(item, video, copy, making);
            return;
        }
        // a file, or a photo or video that could not be made ready here: sent as it is, under its own name
        item.Video = false;
        item.File = (Path.GetFileName(copy), Prepare.Bytes(copy) ?? 0);
        Prepared(item, new Made(copy, Path.GetFileName(copy), null, 0, 0, null), null, making);
    }

    /// He trimmed a video in the tray: what was on its way is dropped and the part he kept is sent in its place.
    /// Trimmed twice quickly, only the second is sent.
    public async void Trim(TrayItem item, (double start, double end)? kept)
    {
        if (!Items.Contains(item) || item.Source is not { } source || item.Kept == kept) return;
        if (item.Attachment is { } id) radio.Desk.Detach(id);
        item.Attachment = null;
        item.Seen = false;
        item.Why = null;
        item.Kept = kept;
        item.Making = Guid.NewGuid();
        var making = item.Making;
        Reserve(item);
        Changed?.Invoke();
        var made = await Task.Run(() => Prepare.Video(source, item.Number, kept));
        Prepared(item, made, source, making);
    }

    /// A photo in the tray, to see full size and draw on: the file made ready from it. Nothing for a video or a file.
    public static string? Drawable(TrayItem item) => !item.Video && item.File == null && item.Made is { } made && System.IO.File.Exists(made) ? made : null;

    /// He drew on a photo in the tray: the picture with his lines takes its place. The new one is given its id
    /// before the old one is let go of, so it goes to the same computer and the tray never loses a picture: when
    /// the core will not take the new one, the old one stays as it was.
    public async void MarkUp(TrayItem item, byte[] drawn)
    {
        var made = await Task.Run(() => Prepare.Photo(drawn, item.Number));
        if (!Items.Contains(item) || made.Failed)
        {
            Prepare.Remove(made.Failed ? null : made.File);
            if (Items.Contains(item)) radio.Show(AirbandRadioMethods.InkWords().NotAdded);
            return;
        }
        var focus = radio.View?.Focus;
        string fresh;
        try { fresh = radio.Desk.AttachLater(null, focus?.Room, focus?.Agent); }
        catch (uniffi.airband_radio.UniffiException e)
        {
            Prepare.Remove(made.File);
            radio.Show(Radio.Wrong(e, AirbandRadioMethods.InkWords().NotAdded));
            return;
        }
        if (item.Attachment is { } old) radio.Desk.Detach(old);
        item.Attachment = fresh;
        item.Seen = false;
        item.Why = null;
        item.Making = Guid.NewGuid();
        Prepared(item, made, null, item.Making);
    }

    /// Made ready (or not): handed to the core under the id it gave when he picked it. It goes with the message he
    /// sent it with, or, still in the tray, with his next one. One a newer trim replaced is thrown away.
    void Prepared(TrayItem item, Made made, string? source, Guid making)
    {
        var here = Items.Contains(item) || sent.Contains(item);
        if (!here || item.Making != making)
        {
            // taken off while it was made, or trimmed again: this one is not sent
            Prepare.Remove(made.Failed ? null : made.File);
            if (!here) Prepare.Remove(source);
            return;
        }
        if (source != null) item.Source = source;
        if (made.Failed)
        {
            item.Why = made.Why;
            // the message it went with says why it was not delivered
            if (item.Attachment is { } gone) radio.Desk.AttachUnmade(gone, made.Why!);
            Changed?.Invoke();
            radio.Refresh();
            return;
        }
        item.Thumb = made.Still;
        item.Made = made.File;
        if (item.Attachment is { } id)
        {
            // a photo: the photo itself, as large as it was sent; anything else its small picture
            var look = made.Whole is { } whole ? new DeskLook(whole.Path, whole.Width, whole.Height, null, false)
                : made.Still is { } still ? new DeskLook(still, made.Width, made.Height, item.Video ? made.Seconds : null, item.Video) : null;
            try { radio.Desk.AttachMade(id, made.File, made.Name, look); }
            catch (uniffi.airband_radio.UniffiException e) { item.Why = Radio.Wrong(e, "It was not sent."); }
        }
        Changed?.Invoke();
        radio.Refresh();
    }

    /// Take one off again before it is sent.
    public void Detach(TrayItem item)
    {
        if (item.Attachment is { } id) radio.Desk.Detach(id);
        Items.Remove(item);
        Forget(item);
        // never sent: what was made of it goes too
        Prepare.Remove(item.Made);
        Changed?.Invoke();
        radio.Refresh();
    }

    /// Let go of the video it was trimmed from and the copy of a file he picked. What was made of it stays: his
    /// line shows its picture.
    static void Forget(TrayItem item)
    {
        Prepare.Remove(item.Source);
        Prepare.Remove(item.Copy);
    }

    /// What went with a message is that message's, as the core says: it leaves the tray at once. Its files stay
    /// while the core still holds it for that message, and are let go of after.
    public void LetGoOfSent(DeskView view)
    {
        var changed = false;
        foreach (var item in Items.ToList())
        {
            var there = item.Attachment != null && view.Uploads.Any(u => u.Id == item.Attachment);
            if (there) item.Seen = true;
            else if (item.Seen)
            {
                Items.Remove(item);
                sent.Add(item);
                changed = true;
            }
        }
        // Attachments restored into the tray by the core (for example after Take back).
        foreach (var u in view.Uploads)
        {
            if (u.State != UploadState.Ready || Items.Any(i => i.Attachment == u.Id)) continue;
            var look = u.Look;
            Items.Add(new TrayItem
            {
                Number = NextNumber,
                Attachment = u.Id,
                Seen = true,
                Video = look?.Video == true,
                Thumb = look?.Still,
                Made = look != null && !look.Video ? look.Still : null,
                File = look == null ? (string.IsNullOrEmpty(u.Name) ? "File" : u.Name, u.Total) : null,
            });
            changed = true;
        }
        foreach (var item in sent.Where(i => !view.Held.Contains(i.Attachment ?? "")).ToList())
        {
            sent.Remove(item);
            Forget(item);
        }
        if (changed) Changed?.Invoke();
    }
}
