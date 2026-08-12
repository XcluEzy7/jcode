# Release-oriented validation stays separate from normal edit-loop checks.

release-check:
    just ci-full
    just feature-check

