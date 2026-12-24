# What NodeDesk is registered with at Google

Signing in needs a file here with the name `client.json`. Without it NodeDesk can be built, and says that this copy cannot sign in.

The file comes from the Google Cloud console, from the project of NodeDesk: **Clients**, the client of the type "Desktop app", **Download JSON**. It looks like this, and the build uses only these two values:

```json
{ "installed": { "client_id": "….apps.googleusercontent.com", "client_secret": "…" } }
```

Google gives a secret to every program for PCs and knows that it cannot stay secret there, because everybody can look into the program. All the same the file does not belong into the repository, and git ignores it. `docs/releases.md` says how the project at Google was made.

To try NodeDesk without an account, build it with `--features pretend` and use the pretended Google of `crates/account/examples/google.rs`.
