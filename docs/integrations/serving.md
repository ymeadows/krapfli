# Serving precompressed `.br` files

Writing `app.js.br` next to `app.js` changes nothing for visitors until the server sends it. The
rules for correct serving:

1. Send the `.br` bytes only to clients whose `Accept-Encoding` request header includes `br`.
2. Respond with `Content-Encoding: br` and the `Content-Type` of the **original** file (for example
   `text/javascript`), not a Brotli type.
3. Send `Vary: Accept-Encoding`, so that caches keep the compressed and uncompressed variants apart.
4. Keep the uncompressed file (and a gzip file if you have one) as the fallback for clients that do not
   send `br`. Browsers only advertise `br` over HTTPS, so plain HTTP requests normally get the fallback.

Always verify with curl, and compare against the original:

```sh
curl -sI -H 'Accept-Encoding: br' https://example.com/app.js | grep -iE 'content-(encoding|type)|vary'
curl -s  -H 'Accept-Encoding: br' https://example.com/app.js | brotli -d | cmp - dist/app.js && echo identical
curl -sI https://example.com/app.js | grep -iE 'content-encoding'    # expect no content-encoding
```

## Files to leave uncompressed

- **HTML that the server changes in each response** (CSP nonces, server-side includes, nginx
  `sub_filter`). The server cannot edit a compressed file, so visitors get the unfilled placeholders.
- **Source maps, unless you publish them on purpose.** A rule that blocks or moves `*.map` does not match
  `app.js.map.br`. The krapfli packages for Node, Vite, and webpack skip source maps by default.

## nginx

nginx serves `.br` files with the `ngx_brotli` module (a third-party module that must be built or
installed and loaded). Its static module is `ngx_http_brotli_static_module`:

```nginx
# in the main context, if the module is dynamic:
# load_module modules/ngx_http_brotli_static_module.so;

location / {
    brotli_static on;      # serve file.br when the client accepts br and file.br exists
    gzip_static on;        # optional: serve file.gz (needs nginx built with http_gzip_static_module)
}
```

With `brotli_static on;` nginx checks for `<path>.br` when the request accepts `br`. Check the
module's documentation for the other values (`off`, `always`). Confirm `Vary: Accept-Encoding` in the
response with the curl commands above, and add it with `add_header Vary Accept-Encoding;` if it is
missing (remember that `add_header` in a nested block replaces headers from outer blocks).

## Caddy

```caddyfile
example.com {
    root * /srv/www
    file_server {
        precompressed br gzip
    }
}
```

`precompressed` makes Caddy look for `file.br` and `file.gz` and serve them with the proper
`Content-Encoding` and `Vary` headers. The order of formats lists your preference.

## Apache

Apache needs `mod_rewrite` and `mod_headers`. This sends `.br` files for the listed types:

```apache
RewriteEngine On

# Serve file.js.br to clients that accept br, when it exists.
RewriteCond %{HTTP:Accept-Encoding} \bbr\b
RewriteCond %{REQUEST_FILENAME}.br -f
RewriteRule ^(.+)\.(js|css|html|svg|json|xml|txt|wasm)$ $1.$2.br [L]

# The rewritten file would be typed by its .br extension, so restore the original type.
<FilesMatch "\.js\.br$">
    ForceType text/javascript
</FilesMatch>
<FilesMatch "\.css\.br$">
    ForceType text/css
</FilesMatch>
<FilesMatch "\.html\.br$">
    ForceType text/html
</FilesMatch>
<FilesMatch "\.svg\.br$">
    ForceType image/svg+xml
</FilesMatch>
<FilesMatch "\.json\.br$">
    ForceType application/json
</FilesMatch>
<FilesMatch "\.xml\.br$">
    ForceType application/xml
</FilesMatch>
<FilesMatch "\.txt\.br$">
    ForceType text/plain
</FilesMatch>
<FilesMatch "\.wasm\.br$">
    ForceType application/wasm
</FilesMatch>

<FilesMatch "\.(js|css|html|svg|json|xml|txt|wasm)\.br$">
    Header set Content-Encoding br
</FilesMatch>
<FilesMatch "\.(js|css|html|svg|json|xml|txt|wasm)(\.br)?$">
    Header append Vary Accept-Encoding
</FilesMatch>
```

In a `.htaccess` file the rules run in per-directory context, and the server config must allow
them with `AllowOverride`. Test with the curl commands above, and see the Apache documentation if the
type or encoding is wrong.

## Object storage and CDNs

To serve precompressed files from object storage, upload each `.br` file under the **original**
key, with metadata that says it is Brotli:

```sh
aws s3 cp dist/app.js.br s3://my-bucket/app.js \
  --content-encoding br --content-type text/javascript \
  --cache-control 'public, max-age=31536000, immutable'
```

Caveats:

- The object is stored once. Storage services do not negotiate on `Accept-Encoding`, so every client
  gets Brotli bytes, including a client that does not accept `br` (rare today, but real: some
  scripts, proxies, and old tools). The object is only valid for clients that accept `br`.
- To keep a fallback, upload the uncompressed (or gzip) variant under a second key or prefix and route
  clients to it, or put a CDN or server in front that does negotiation.
- Set `Content-Type` yourself, because the key (`app.js`) and the body no longer agree.
- Whether a CDN passes `Content-Encoding: br` through unchanged, caches variants by `Accept-Encoding`,
  or recompresses on its own depends on the product and plan. Check that product's documentation
  rather than assuming.
- Most storage tools have a flag for `Content-Encoding` metadata (the example above uses the AWS CLI).
  Check your tool's documentation for the exact flag.

## Do not double compress

If a server or CDN also compresses on the fly, make sure it does not recompress a response that
already carries `Content-Encoding: br`. Check your server's or CDN's documentation for how it treats
responses that already have a `Content-Encoding`, and confirm with curl that the result is a single `br`.
