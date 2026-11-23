# AUR draft (not published)

Distribution is via GitHub Releases. This PKGBUILD is kept as a starting point if the package
ever goes to the AUR; its `source` points at the GitHub repository and its units use `/usr/bin`
paths instead of `%h/.local/bin`.

Regenerate metadata before submitting:

```sh
makepkg --printsrcinfo > .SRCINFO
```
