# Releases

A release is a `vX.Y.Z` tag on `main`. Update in the app moves the checkout to the newest one, whatever branch it is on
([ADR-0091](adr/0091-a-release-is-a-version-tag-and-update-moves-the-checkout-to-the-newest-one.md)).

## Make a release

Check that CI is green on `main`, then tag it. Update ignores a tag with another form, such as `v0.2.0-rc.1`.

```bash
make tag-release RELEASE=v0.2.0
```

## Run a stable version while you develop

Give your own assistant a checkout of its own, so that the branches and tags you test do not touch it. Your conversations are not in a checkout, so it picks up the ones you already have.

1. In the checkout you develop in, get the newest `main`:

   ```bash
   git switch main && git pull
   ```

2. In the same checkout, create the stable one. This makes the folder `~/personal-assistant-stable`, puts the newest release in it and copies your `.env`, `config.toml` and `.model`:

   ```bash
   make stable-checkout
   ```

3. Quit the assistant if it is running, then build the desktop app from the stable folder and install it:

   ```bash
   make -C ~/personal-assistant-stable desktop-install
   ```

4. Open Personal Assistant from `/Applications` (on Linux, from the launcher). It runs the version in the stable folder.

Without the desktop app, use `make stack` or `make assistant` in the stable folder instead of steps 3 and 4. For another folder, add `STABLE_DIR=/path/you/want` to step 2.

Keep developing in your first checkout: check out any branch or tag there and run `make dev`, which has its own ports and `dev.db`. Update does not rebuild the desktop app itself, so run step 3 again after a change in `desktop/`.
