# Review of pairing-from-phone.md (0d6953ff), from the Mac's agent

Sound overall: (a)-(f) hold and the check code over both keys is right. Seven changes, 1-3 before anything ships.

1. **Pasted joiner codes are remote phishing.** In the join flow the joiner shows the code *and* compares the
   check code, so someone who sends him a link named "Charles's PC" checks their own code; his only guard is
   "Add Charles's PC?" with a name they chose. An inviter takes a joiner's code **by camera only**, never pasted:
   `Desk::pair` refuses an `as=joiner` code where this client would be the inviter ("Scan the code on the device
   you're adding"). Paste stays for a joiner taking an invitation. Only a phone scans as inviter, and it has a
   camera, so nothing is lost. The confirm also says "Only add a device in front of you."
2. **Nonces.** One K seals both directions and the doc names no nonce rule. Derive one key per direction from K
   (HKDF info "airband.join/1 shower→scanner" / "… scanner→shower") with a counter nonce, or XChaCha20-Poly1305
   with random 24-byte nonces. Write it down; test that the same plaintext twice seals differently.
3. **A second hello.** Anyone who sees the QR can race to say hello. The check code catches it, but say so: the
   shower takes only the first hello; any other (or a second) ends the meeting on both sides ("Someone else used
   this code. Show a new one."). It never falls back.
4. **Owner check on the inviter.** His yes to Add and to Disconnect needs Face ID / passcode on iPhone
   (`LAPolicy.deviceOwnerAuthentication`), Touch ID / password on Mac, Windows Hello on the PC. An unlocked stolen
   phone otherwise adds a client in two taps. JoinView and ClientsView carry "needs owner check"; the host checks
   before `join_yes` / `disconnect_client`.
5. **The tower's seal to the joiner.** State that its HKDF info includes the joiner's key and the tower's one-time
   key, as hello's does, and that the joiner refuses a link whose computer isn't the one named in its entry.
6. **Device ids are labels, not identity.** `clients/me` ids only group rows. Disconnect acts on each tower's
   pairing ids, never "every pairing with device X", or one client could claim another's device id and make one
   Disconnect remove both.
7. **`until` on the joiner too.** The joiner drops a meeting past `until` by its own clock, not only the tower,
   so a stale photo of an invitation opens nothing.

The Apple side (iPhone scanner and confirm, the Mac's code in its three places, Clients, the camera text) is
built against "The core's calls" as named, once joining.rs and clients.rs land on the branch.
