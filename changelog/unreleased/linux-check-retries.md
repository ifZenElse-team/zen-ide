## repository

### Fixed

- The check of the Linux packages in containers asks for the distribution's tools up to four times,
  with a pause, and from the second time takes Ubuntu's packages from the mirror next to the hosted
  runners, so an archive that is out of reach no longer fails a release or its dry run.
