## ides

### Fixed

- A click in the empty area below a file's last line puts the caret on the last line, at the
  column nearest the pointer (its end when the pointer is right of the text), and gives the editor
  the keyboard; **⇧**-click, dragging, double and triple clicks, **⌥**-clicks and the right-click
  menu work from there too. A click below a folded region at the end of the file stops before the
  fold. The gutter below the last line no longer sets a breakpoint on the last line or selects it.
  In the diff viewer, a click below the text of a pane that can be edited puts the caret at its end.
