# Test Fixtures

Plain values shared by the workspace's tests, such as deterministic addresses built from a readable seed string.

It has no SVM dependency, so the lightweight interface and client crates can use it without building LiteSVM or the Solana SDK. Keeping `solana-sdk` out also means it doesn't switch on extra features in shared dependencies for their tests only, which could hide a feature missing from a crate's own manifest.
