# lens and capture

Pictures of live sites, for the project page and the project list.

- **lens** notices each production deployment that goes `live`, queues a picture of it
  in `site_previews`, and works through the queue: it signs a two-minute upload URL
  for one WebP object and asks `capture` to take the picture. It holds the database
  role and the storage key, and never loads a site.
- **capture** keeps one headless Chromium warm. Each picture gets a fresh browser
  context, closed afterwards; the process exits after `CAPTURE_MAX_PICTURES` and is
  restarted clean. It holds no credentials, and its network policy lets it reach the
  public internet and object storage only.

A picture never delays a release: it is taken after the deployment is `live`.

## How a picture is taken

1. Load the site at 1280×800 in a fresh context.
2. Refuse anything that did not answer 2xx, with the status as the reason.
3. Wait for the network to go quiet (at most 8 s), then for fonts and every image on
   the first screen to finish decoding (at most 2.5 s). Without the second step a
   large photo is caught half-drawn.
4. Ask Chromium for a WebP at half scale (640×400, quality 70). Chromium encodes it;
   nothing here decodes or re-encodes an image.
5. Upload it to the signed URL.

Measured on a laptop: about 1 s for a simple page, 2.6 s for a real portfolio site
fetched over the internet, 10 to 25 KB per picture.

## Running the tests

```sh
cargo test --manifest-path workers/Cargo.toml -p ryokai-capture
CAPTURE_CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
  cargo test --manifest-path workers/Cargo.toml -p ryokai-capture --test end_to_end
cargo test --manifest-path workers/lens/db-tests/Cargo.toml
```

The end-to-end test takes a real picture through a real browser and is skipped
without `CAPTURE_CHROME`. The `lens` database tests need Docker.
