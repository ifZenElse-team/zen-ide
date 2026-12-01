## repository

### Fixed

- The check of the Linux packages in containers asks for the distribution's tools up to four times,
  with a pause, so a mirror that does not answer for a minute no longer fails a release or its dry
  run.
