# Chat parts

| Part | State |
|:--|:--|
| markdown-view | Built (`MarkdownView`, `markdown_headings`, and `markdown_embeds` for the notes that a text draws in place). See [Text in Markdown](#text-in-markdown). |
| code-editor | Built (`CodeEditor` over a `CodeEditorState`, on gpui-base's editor). Read-only code is `CodeBlock`, `CodeText`, `CopyButton`. See [The code editor](#the-code-editor). |
| emoji-picker | Built (`EmojiPicker` over an `EmojiMemory`). The emoji are in the crate, so there is no loading or failed state. The app keeps the recent emoji and the skin tone between runs. On a few Apple glyphs, gpui cuts one side (the saluting face, the pushing hands). |
| reaction-bar | Built (`ReactionBar`). |
| call-tile | Built (`CallTile`). The video is an image that the app passes, with a new image for each frame. |
| call-stage | Built (`CallStage`). |
| call-bar | Built (`CallBar`). |
| composer | Built (`Composer` over a `ComposerState`). The app records and transcribes, and reports its progress (`Dictation`). The app passes the players of an attached video and an attached sound as elements. |
| message-composer | Built (`MessageComposer` over the same `ComposerState`). The preview is a markdown-view, so it shows a diagram as its source. |

## Text in Markdown

`MarkdownView` reads a text as GitHub does.

- [RaTeX](https://github.com/erweixin/RaTeX) lays out a formula by the rules of KaTeX, and the view paints it in the fonts
  of KaTeX. This adds about 1.5 MB to a program. A formula moves to the next line as a unit. A tall formula makes every
  line of its paragraph equally tall. A copy of a formula gives its source.
- A diagram shows as its source in code. Only one crate draws the diagrams of Mermaid (merman). It adds 25 MB and six
  minutes to a release build, which is too much for every app that shows a text.
- An image among words shows as its alt text and address. A gpui text has one height for all its lines, and the height of
  an image is not known before it loads. A part among words is under them.
- The link back from a footnote has no message id. Its name is English unless the app gives one with `back_name`.
- Quotes, lists and notes nest to 20 levels. The view draws deeper content as words.
- A highlight can continue over a line break in its paragraph.
- An image or a file that is embedded with `![[..]]` goes through `resolve_url`.
- A link is live only when a press on it does something:
  - Its address is `http`, `https`, `mailto` or `tel`, also after `resolve_url`. The system opens it.
  - Its address starts with `#`. The view goes to that heading.
  - The app follows links itself, with `on_link` or with `set_link_opener`. Then a relative address is live, and each
    scheme that `link_schemes` permits.
  - Other links show as text.
- In a text of more than 100 rows (a block, or an item of a list), the view draws only the rows in sight.
  - It estimates the heights of the other rows until it draws them. The visible text stays in its place while the heights
    change.
  - A selection copies the rows between its ends, drawn or not.
  - A screen reader gets only the drawn rows. One very long table or code block is still one row.
  - If a scroll area does not have the library's scrollbar, give it with `scrolls`. If you do not, the text can move
    while the heights above it change.

## The code editor

- The words of the find bar and of the go-to-line bar have no message ids. `CodeEditor::phrases` gives them in the
  language of the app.
- Some text is always English:
  - the reasons why a value could not be checked
  - the names of types in a completion ("array of", "or null")
  - the descriptions of jq functions
- The web's `doc` is a `SharedDocument`. `CodeEditorState::shared` makes editors of it, in one window or in several.
  `SharedDocument::set_text` clears the undo history, but the web keeps it.
- A field grows with its text. `max_height` limits it, and `fill` gives it all the space of its container.
- Text after 1 MB has no colors and no checks. The content of a `script` or a `style` in HTML has no colors.
- Headings and strong words in Markdown have the semibold weight, and emphasized words are italic. They use a font family
  that contains every cut of the code font (`assets::EDITOR`), because gpui-base's editor sets a text in one family.
- With the line numbers off, a line with a problem has no dot, because gpui-base's gutter is also off.
- `CodeLanguage::named` gives the language of a Markdown code block, and `CodeLanguage::for_file` that of a file. For
  Rust, TypeScript, Go, CSS, TOML and others, `sokkel-highlight` of sokkel-rs finds the tokens (`CodeLanguage::Source`).
  These languages are only colored: the editor does not check them and offers no words.
- `plugins::register_plugins` installs the languages of a domain crate, and `CodeLanguage::Plugin(name)` draws them.
  `CodeLanguage::for_media_type` finds them, or a language of this crate, by media type.
- The web's `onFollowLink` is an event. With `links`, also an empty list, a click on a `[[link]]` with Mod held emits
  `CodeEditorEvent::Follow`. While the key is held, the links are underlined, and the pointer is a hand over a link.
- An app's own keys (`keys`) are gpui actions that are bound around the editor.
- The keyboard hint `codeEditor.leave` is the description of the box for a screen reader.
