# ronald-drawnui TODO

How this repo is kept (private; mdm/ronald is the `upstream` remote):
- `ronald-core` changes: upstream style (`cargo fmt`, his tests), one feature per `core/<name>`
  branch, additive to his `Driver` API, never mixed with frontend commits: each can become a
  pull request to mdm/ronald if we ever decide to.
- `ronald-drawnui` is our own app: menus, settings and system UI are designed by us.
- `ronald-egui` stays untouched. Merge upstream master regularly.

Found while building the first version; none of it blocks the main path.

- Sound: an AudioSink for DrawnUI hosts (planned next phase).
- Tape: `.cdt` loading is empty in ronald-core (`cdt_file.rs`).
- Snapshots: `.sna` is empty in ronald-core; `Driver::save_snapshot` / `load_snapshot` are `todo!()`.
- Browser: no way to insert a disk yet (no file dialog on emscripten). DrawnUI for Rust has no
  file drop on any host: an engine feature, needs a decision first.
- Joystick: arrows + a fire key as CPC joystick 0, switchable (games that read only the joystick).
- Models: 464 / 664 choice (needs their ROMs; 6128 only now).
- Phones: an on-screen CPC keyboard for Android / iOS.
- Desktop hover on the toolbar buttons is coded but not seen by me (I do not move the mouse).
- Recent lines are kept on the desktop only (the browser forgets them on reload).
- Eject disk: ronald-core has no eject yet (Driver::load_disk only).
