## ides

### Security

- The library that verifies the signatures of the release list and the plug-in catalog is updated
  to the version that fixes RUSTSEC-2026-0620: on x86-64 processors with AVX-512 a signature check
  could compute a wrong result.

## toolbox

### Security

- The library that verifies the signature of the release list is updated to the version that fixes
  RUSTSEC-2026-0620 (a wrong result of a signature check on x86-64 processors with AVX-512).

## repository

### Changed

- `deny.toml` lists RUSTSEC-2026-0620 for curve25519-dalek 4.1 of the TLS provider: that version
  has the faulty backend only when compiled with a nightly compiler, and Zen IDE builds with stable.
