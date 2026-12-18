# Test Fixtures

Plain values and helpers shared by the workspace's tests.

It has no SVM dependency, so the lightweight interface and client crates can use it without building LiteSVM or the Solana SDK. Keeping `solana-sdk` out also means it doesn't switch on extra features in shared dependencies for their tests only, which could hide a feature missing from a crate's own manifest.
