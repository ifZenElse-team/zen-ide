## ides

### Fixed

- Spell checking no longer stops for the rest of the session on a file with Cyrillic, CJK, emoji or
  accented text: a name written after such text (for example `имя AS name` in SQL) is checked and
  underlined in its place, and words that end in a character such as `₂` are judged without a crash.
  Should the check of one file still fail, the failure is listed under internal errors and the
  other files go on being checked.
