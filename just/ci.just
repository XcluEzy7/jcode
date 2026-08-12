# Stable entry points used identically by local developers and GitHub Actions.

ci-quality: quality

ci-full:
    just quality
    just test
    just test-doc

