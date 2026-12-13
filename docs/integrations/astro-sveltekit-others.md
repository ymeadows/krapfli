# Astro, SvelteKit, and other Vite-based tools

These tools build with Vite, so [`vite-plugin-krapfli`](vite.md) can be added to their Vite config:

- Astro: `vite: { plugins: [krapfli()] }` in `astro.config.mjs`.
- SvelteKit: `plugins: [sveltekit(), krapfli()]` in `vite.config.js`.
- Others (Nuxt, Remix, Qwik, Solid Start, and so on): check where the framework accepts Vite plugins.

## Prefer a post-build step for the final directory

Frameworks do more work after Vite finishes: prerendering pages, and copying files into an
adapter's output folder. A Vite plugin only sees what Vite wrote into `build.outDir`. For example,
SvelteKit's `adapter-static` assembles its `build/` folder from `.svelte-kit/output` after Vite is
done, so the plugin would compress the intermediate files, not the folder you deploy.

The reliable approach for these frameworks is to run `krapfli-dir` on the directory you actually
deploy ([esbuild-and-scripts.md](esbuild-and-scripts.md)):

```json
{ "scripts": { "build": "astro build", "postbuild": "krapfli-dir dist --effort 5" } }
```

Look up the real output directory in your framework's documentation, since it differs by adapter.
Frameworks also run several Vite builds (client, server). The plugin skips SSR builds by default.

## Avoiding double work

Some adapters can already write `.br` files. SvelteKit's `adapter-static` and `adapter-node`, for
example, have a `precompress` option that produces gzip and Brotli files. If an adapter or plugin in
your project precompresses:

- Turn its precompression off (for SvelteKit, `precompress: false`) and let krapfli produce the
  `.br` files, or
- Keep it, and do not add krapfli.

Running both makes the second one repeat or overwrite the first. Confirm what is on disk after a build:

```sh
find <output-directory> -name '*.br' | head
```
