# What pictures cannot show

All checks draw without a window. The checks on this page need a person, a real window and a few minutes. Use `make runs`
for an app, and `make storybook` for the parts on this page. If something is wrong, write it beside the line.

## Typing
- [ ] Text field, text area, code editor, message composer: type æ, ø, å, and `[` `]` `{` `}` `|` `\` with Option on a Norwegian keyboard.
- [ ] Use a dead key and an input method (é from ´ then e; a Japanese or Chinese keyboard). The unfinished word has an underline, and the text field gets it once.
- [ ] Cut, copy, paste and undo. Paste a picture and a file into the composer.
- [ ] Open a file of a few thousand lines in the code editor. There is no lag between the key and the letter.

## Moving
- [ ] Use the trackpad and the wheel in a table of 50,000 rows, a tree, a chat list, and a scroll area inside another.
- [ ] Zoom and pan the map, the graph, the 3D scene and the clip timeline.
- [ ] Drag a card on the board, a dashboard panel, a docked panel, the edge of a table column and the edge of the rail. Release outside the window.
- [ ] Look at what moves by itself: the sweep of the radar, the links with flow, the tracks, the toasts, and dialogs when they open. Make sure that it all stops with Reduce Motion on.

## Sound
No person has listened to the sound yet, because all checks play without an output. Start at a low volume. Use `make app NAME=music`, `podcast`, `video` and `cut`.
- [ ] Music: a song starts clean and immediately. There is no crackle during one minute, also while you drag the window and change its size.
- [ ] Seek: press and drag along the bar during playback. There is no click, and the highlighted words are the words that you hear.
- [ ] Speed: change it from 0.5 to 2 during playback, for a song and a voice. The pitch does not change, a voice stays clear, and there is no click.
- [ ] Volume: drag it up and down, mute, pause and play. There is no click and there are no steps.
- [ ] Crossfade at 8 s: the next song becomes louder under the last song, evenly. A skip in the middle of the crossfade ends it.
- [ ] Podcast: "Hear the summary" pauses the episode, and stops when you leave its page. The sleep timer stops the episode.
- [ ] Video: the sound agrees with the picture, and the next video starts with its own sound.
- [ ] Cut: you hear only the tracks that are not muted. You hear an edit during playback a moment later. There is no sound at 2x and backward. Listen to the start of the loop.
- [ ] The picture of the sound moves with the sound, also through wireless headphones.
- [ ] Unplug headphones and plug them in during playback, with and without a wire. Select a different output in the settings of the system. The sound continues through the new output, at its own pitch.
- [ ] No output at all: a note tells you once, and the playhead continues. Plug in an output: you hear the sound again within a few seconds.
- [ ] Let the machine sleep and wake during playback. Quit, close the window and reset the demo during playback: the sound stops, with no crack.
- [ ] After a pause of half a minute, the system does not show the app as playing. When you play again, the sound starts within a moment.
- [ ] On Linux: do the same checks with PipeWire or the ALSA device of PulseAudio.

## The system
- [ ] File picker: choose a file, cancel, choose several files, and drop a file from Finder.
- [ ] Export a chart from the head of a panel on the overview. Check SVG and PNG, the save dialog, cancel, and the files when you open them.
- [ ] Change macOS between dark and light while the app is open. Move the window between a Retina screen and a standard screen.
- [ ] Keep the app in the background for ten minutes. It does no work, and it is correct again when it comes back.
- [ ] The window: drag it by the head of the rail and by the top bar. Double-click there to zoom it.
- [ ] The window buttons do not cover the page when the rail is wide, when it is folded, and in full screen.
- [ ] Use Cmd+Q, Cmd+W, Cmd+H, Cmd+M and the red button. Use Cmd+C and Cmd+V in a field.
- [ ] Open the second window of the presenter on a second screen.
- [ ] Load map tiles from a real server (`--features http`).

## Without a mouse, without a screen
- [ ] Tab through a form, a dialog, a menu with a submenu, and a table. The ring is always visible, and Escape closes one thing at a time.
- [ ] VoiceOver: a field says its name, value and error. A table, a tree and a menu say where you are.
- [ ] VoiceOver says a toast, a failed page and a row that the keys move when each occurs, once each.
