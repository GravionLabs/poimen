# Workflows (`.github`)

- A new job of `workflows/ci.yml` goes into `needs` of its job `ci`: only `ci` is a required check, and it passes whatever a job outside its `needs` does.
