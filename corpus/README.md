# Benchmark corpus

This directory holds the benchmark corpus definition for krapfli. The files themselves are
not committed: `corpus/data/` is git-ignored and is rebuilt from `manifest.toml` by

```sh
cd bench
uv run krapfli-bench corpus fetch                  # everything except the large files
uv run krapfli-bench corpus fetch --include-large  # also enwik8 (100 MB)
uv run krapfli-bench corpus verify                 # re-check checksums of files on disk
```

`manifest.toml` is the source of truth. Every entry records the source URL (or the
generator for synthetic files), the SHA-256 and size of the final file, the license, the
content category, the corpus it came from, and the split. `fetch` refuses to keep a file
whose checksum differs from the manifest, so a result is always tied to exact bytes.
`krapfli-bench corpus pin` fills in checksums for newly added entries.

## Design

- Individual files, not tarballs. Archives (Canterbury, Calgary) are downloaded once into
  `corpus/data/.archives/` and the members are extracted and hashed individually.
- Splits are `dev` (about 60%) and `heldout` (about 40%), stratified by category. Use `dev`
  for tuning and experiments. The held-out split exists only to measure whether a gain
  generalizes. Every web library (React, jQuery, Bootstrap, ...) appears in exactly one split,
  so held-out files never share a library with dev files. `bench/tests` enforces this.
- Categories: `text`, `source`, `js`, `css`, `html`, `json`, `xml`, `svg`, `wasm`, `font`,
  `binary`, plus synthetic edge cases `tiny`, `repetitive`, `incompressible`, `synthetic`.
  Already-compressed real files (woff2, PNG, JPEG) are in `font` and `binary`.
- `large = true` marks enwik8 (100 MB). It is excluded unless you pass `--include-large`.
- Synthetic files come from a SHA-256 counter-mode generator with fixed seeds
  (`bench/src/krapfli_bench/synthetic.py`), so they are identical on every platform and
  Python version. `krapfli-bench corpus fetch` regenerates them.

## Provenance and licensing notes

- **Canterbury, Large Canterbury, Calgary.** The canonical host (corpus.canterbury.ac.nz)
  rejects non-browser clients with HTTP 403, so the original 1990s archives are fetched
  from the Internet Archive's copy of those URLs. The checksums pin the exact bytes. These
  corpora are widely redistributed for compression research.
- **Silesia.** The original host (sun.aei.polsl.pl) serves a certificate chain that
  Python's TLS stack rejects, so the per-file zips from the MiloszKrajewski/SilesiaCorpus
  GitHub mirror are used. Extracted sizes match the published Silesia sizes
  (for example dickens is 10,192,446 bytes). Silesia components carry their own licenses
  (see the corpus page); the corpus is distributed for research use.
- **enwik8** (Large Text Compression Benchmark). First 10^8 bytes of the 2006-03-03
  English Wikipedia XML dump, CC BY-SA.
- **Web assets** are pinned by package version through jsDelivr (npm and GitHub tags or
  commit SHAs), by dated W3C URLs, by IETF RFC numbers, by Unicode release number, and by
  Wikipedia `oldid` revisions. Wikimedia Commons files are not version-pinned by URL; their
  checksums are the pin (a changed upstream file fails verification instead of silently
  changing results). Per-file licenses are listed below; they are the upstream licenses.
  The files are used only to benchmark compression and are not redistributed by this
  repository.
- **Synthetic files** are generated, CC0.

If an upstream URL disappears, `fetch` reports the file as an error and the benchmark
refuses to run on a corrupt or missing corpus. Replace the URL (keep the checksum if the
bytes are identical) or re-pin the entry and record the change.

## Summary

| split | files | bytes | files (excluding large) | bytes (excluding large) |
|---|---:|---:|---:|---:|
| dev | 106 | 296,405,598 | 105 | 196,405,598 |
| heldout | 72 | 178,553,132 | 72 | 178,553,132 |

| category | dev files | dev bytes | heldout files | heldout bytes |
|---|---:|---:|---:|---:|
| binary | 12 | 83,371,406 | 6 | 17,023,426 |
| css | 7 | 792,963 | 8 | 7,267,731 |
| font | 2 | 576,216 | 4 | 1,443,636 |
| html | 6 | 2,825,206 | 5 | 9,911,902 |
| incompressible | 3 | 1,104,561 | 2 | 214,486 |
| js | 12 | 3,203,322 | 13 | 17,404,761 |
| json | 10 | 4,792,144 | 3 | 1,798,615 |
| repetitive | 3 | 6,291,456 | 1 | 1,048,576 |
| source | 12 | 23,224,764 | 9 | 3,777,671 |
| svg | 5 | 521,466 | 4 | 146,661 |
| synthetic | 3 | 526,336 | 4 | 1,836,032 |
| text | 20 | 51,206,164 | 4 | 52,902,068 |
| tiny | 2 | 31 | 2 | 201 |
| wasm | 3 | 11,036,143 | 4 | 63,056,901 |
| xml | 5 | 6,933,420 | 3 | 720,465 |

(Counts exclude the large enwik8 file.)

## Files

`id` is the path under `corpus/data/`. `source` is the download URL, the archive member (`url#member`), or the generator name.

### calgary

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `calgary/bib` | dev | text | 111,261 | `0f1a13936e358191533aca4a32ff42906d1b7f641f3afb0a90458b2410419fcf` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#bib |
| `calgary/book1` | heldout | text | 768,771 | `9ffa47cd93bccd732f20e0c304203cfbc1b8a91bedac536e2d8f6051003d9951` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#book1 |
| `calgary/book2` | dev | text | 610,856 | `c8538730cf2ce6a243acf3eb299c43d619b5c695d892f4884df796c13081fdf8` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#book2 |
| `calgary/geo` | heldout | binary | 102,400 | `913ff6f45610599020c02f543a0d5a1f46cf772412e25a568b683d23db8c447d` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#geo |
| `calgary/news` | dev | text | 377,109 | `7f0482f9774681429eb7021050c17966f6acf19450e170de6611e1ed953d42e8` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#news |
| `calgary/obj1` | dev | binary | 21,504 | `8c06109caffd7e794516e4ed10095b0238ea8df63ed66840907cd4dd23e2cf72` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#obj1 |
| `calgary/obj2` | heldout | binary | 246,814 | `8b3e7f028bfefaebdd48a791060a1ab11d1ffd9bf27e0d63b15e58dda0deb984` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#obj2 |
| `calgary/paper1` | dev | text | 53,161 | `8d9c42d9fa58b5bce1a8b5fae3cc27c9eb7cc7a032bc12a633d44e816497e143` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#paper1 |
| `calgary/paper2` | dev | text | 82,199 | `dc4b9cf68094c632a920f4e76d0a0a8b9617b624c36928ca46a5d29798c5bbbe` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#paper2 |
| `calgary/pic` | dev | binary | 513,216 | `0ec3a75089bb52342813496b17e51377bc9eba3cb519a444d67025354841d650` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#pic |
| `calgary/progc` | heldout | source | 39,611 | `151377a9d6aa9b7e872000269707a15e2b038c826340628e6f4d8b4db9ec3c19` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#progc |
| `calgary/progl` | dev | source | 71,646 | `9388db0cfb71ffbe5687d381819a5ff69cdd992d6931e0cf81a310a1caed0ba0` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#progl |
| `calgary/progp` | dev | source | 49,379 | `d0cd70ab5f7381a8584b25fa73b3608571a17ee1042cc5c546f63b904614d1bc` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#progp |
| `calgary/trans` | dev | text | 93,695 | `117a00c6af3e1c57f20013a8f1b468158f70634f685a348bedb7e4069cdd576a` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#trans |

### canterbury

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `canterbury-large/E.coli` | dev | binary | 4,638,690 | `9125dfd87315961ef4286f3856098069e050cc3a2abe65735fe43e69d1996f40` | Canterbury Corpus terms (free research use) | large corpus 1997 | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/large.tar.gz#E.coli |
| `canterbury-large/bible.txt` | heldout | text | 4,047,392 | `4e0a7e8dff7d9c82dbded57305c0ca3cdd3c4ca014db27121782fe9710f4723f` | Canterbury Corpus terms (free research use) | large corpus 1997 | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/large.tar.gz#bible.txt |
| `canterbury-large/world192.txt` | dev | text | 2,473,400 | `1aebdc97d29904b25791da9aa32be90b69d7da6dc0ac9b95512ed27ed40d2112` | Canterbury Corpus terms (free research use) | large corpus 1997 | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/large.tar.gz#world192.txt |
| `canterbury/alice29.txt` | dev | text | 152,089 | `7467306ee0feed4971260f3c87421154a05be571d944e9cb021a5713700c38f0` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#alice29.txt |
| `canterbury/asyoulik.txt` | dev | text | 125,179 | `eaa3526fe53859f34ecdf255712f9ecf0b2c903451d4755b2edaa2e2599cb0fc` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#asyoulik.txt |
| `canterbury/cp.html` | dev | html | 24,603 | `e0cd21cef5b6c4069461e949be100080c3ce887de6f1dd8626c480528efaaf61` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#cp.html |
| `canterbury/fields.c` | dev | source | 11,150 | `85d73e354cc50cec76cb5a50537cf8dc035f8cbb8480f9e1cbe2f7d6c23393c7` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#fields.c |
| `canterbury/grammar.lsp` | dev | source | 3,721 | `1b0805dfc0ae706b35aac2bb4e15f02485efd24dda5dbd29de7b2f84d1a88c15` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#grammar.lsp |
| `canterbury/kennedy.xls` | dev | binary | 1,029,744 | `9af47239ca29dfe20e633f80bbbb9a4cc9783d0803d7b2b5626f42e4c3790420` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#kennedy.xls |
| `canterbury/lcet10.txt` | dev | text | 426,754 | `5314ba1dbb03f471df88bec6cd120a938ef60d0fd3511c5c1dce61bf7463245f` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#lcet10.txt |
| `canterbury/plrabn12.txt` | dev | text | 481,861 | `07e2e0b461af78c7c647cb53dab39de560198e16f799b4516eccf0fbd69f764c` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#plrabn12.txt |
| `canterbury/ptt5` | heldout | binary | 513,216 | `0ec3a75089bb52342813496b17e51377bc9eba3cb519a444d67025354841d650` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#ptt5 |
| `canterbury/sum` | heldout | binary | 38,240 | `ee5733cd76ecc2f9d8ff156adc3c02a7a851051dcf43a2d56ff4ee4ff606bdb3` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#sum |
| `canterbury/xargs.1` | dev | text | 4,227 | `c58aeb5d2d1e12751d47e7412b45784405fc30a5671b03d480fa05776e183619` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#xargs.1 |

### lctb

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `lctb/enwik8` (large) | dev | xml | 100,000,000 | `2b49720ec4d78c3c9fabaee6e4179a5e997302b3a70029f30f2d582218c024a8` | CC BY-SA (Wikipedia text dump 2006-03-03) | enwik8 | https://mattmahoney.net/dc/enwik8.zip#enwik8 |

### silesia

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `silesia/dickens` | dev | text | 10,192,446 | `b24c37886142e11d0ee687db6ab06f936207aa7f2ea1fd1d9a36763c7a507e6a` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/dickens.zip#dickens |
| `silesia/mozilla` | dev | binary | 51,220,480 | `657fc3764b0c75ac9de9623125705831ebbfbe08fed248df73bc2dc66e2a963b` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/mozilla.zip#mozilla |
| `silesia/mr` | heldout | binary | 9,970,564 | `68637ed52e3e4860174ed2dc0840ac77d5f1a60abbcb13770d5754e3774d53e6` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/mr.zip#mr |
| `silesia/nci` | dev | text | 33,553,445 | `fc63a31770947b8c2062d3b19ca94c00485a232bb91b502021948fee983e1635` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/nci.zip#nci |
| `silesia/ooffice` | heldout | binary | 6,152,192 | `e7ee013880d34dd5208283d0d3d91b07f442e067454276095ded14f322a656eb` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/ooffice.zip#ooffice |
| `silesia/osdb` | dev | binary | 10,085,684 | `60f027179302ca3ad87c58ac90b6be72ec23588aaa7a3b7fe8ecc0f11def3fa3` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/osdb.zip#osdb |
| `silesia/reymont` | heldout | text | 6,627,202 | `0eac0114a3dfe6e2ee1f345a0f79d653cb26c3bc9f0ed79238af4933422b7578` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/reymont.zip#reymont |
| `silesia/samba` | dev | source | 21,606,400 | `93ba07bc44d8267789c1d911992f40b089ffa2140b4a160fac11ccae9a40e7b2` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/samba.zip#samba |
| `silesia/sao` | dev | binary | 7,251,944 | `c2d0ea2cc59d4c21b7fe43a71499342a00cbe530a1d5548770e91ecd6214adcc` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/sao.zip#sao |
| `silesia/webster` | heldout | text | 41,458,703 | `6a68f69b26daf09f9dd84f7470368553194a0b294fcfa80f1604efb11143a383` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/webster.zip#webster |
| `silesia/x-ray` | dev | binary | 8,474,240 | `7de9fce1405dc44ae5e6813ed21cd5751e761bd4265655a005d39b9685d1c9ad` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/x-ray.zip#x-ray |
| `silesia/xml` | dev | xml | 5,345,280 | `0e82e54e695c1938e4193448022543845b33020c8be6bf3bf3ead2224903e08c` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/xml.zip#xml |

### synthetic

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `synthetic/base64-random-256k` | dev | synthetic | 262,144 | `d0b7137d744987e3960b017f2e0bf698cdcf5485792471b6e1a3e9f63f0b7562` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `base64-random-256k` |
| `synthetic/counter-u32-1m` | heldout | synthetic | 1,048,576 | `21b9bf484e8bb6ca346d2cd113f24594cadb15c31c3e6ea4bd99897b1e728282` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `counter-u32-1m` |
| `synthetic/empty` | dev | tiny | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `empty` |
| `synthetic/json-512k` | heldout | synthetic | 524,288 | `a891d28ecbb50aacaf18a496ae11dd4824ad6f058973833ee4b310a2ddf10f1b` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `json-512k` |
| `synthetic/one-byte` | heldout | tiny | 1 | `559aead08264d5795d3909718cdd05abd49572e84fe55590eef31a88a08fdffd` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `one-byte` |
| `synthetic/random-1k` | dev | incompressible | 1,024 | `92f4c2eb8cd72e57e6b825278cd71fc91fc2f8ecec8dbd405f6175b69929d629` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `random-1k` |
| `synthetic/random-1m` | dev | incompressible | 1,048,576 | `0ab768f2e82ea7ba27c49b77fa82ba86037a8d349b137d19efa612520822d5cb` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `random-1m` |
| `synthetic/random-64k` | heldout | incompressible | 65,536 | `fb15043273db20009c53796ebdc0f0e9aca922900e9542c0ca755fdb4f926585` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `random-64k` |
| `synthetic/repeat-a-1m` | dev | repetitive | 1,048,576 | `9bc1b2a288b26af7257a36277ae3816a7d4f16e89c1e7e77d0a5c48bad62b360` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `repeat-a-1m` |
| `synthetic/repeat-pattern61-1m` | heldout | repetitive | 1,048,576 | `7ad47dd63add239df4568738455360501f3bb609d3d95340180752701d0f4ae3` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `repeat-pattern61-1m` |
| `synthetic/skewed-bytes-256k` | heldout | synthetic | 262,144 | `4582508c5a888891b16a0ced22e79272c7556bb56bf4483d6a6a9d2699b199d5` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `skewed-bytes-256k` |
| `synthetic/small-json-1k` | heldout | synthetic | 1,024 | `6c410199ceda748bc2a9a0dbd25a1eda43572cc88fe7efd4c54b37224f3ef0c4` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `small-json-1k` |
| `synthetic/small-text-2k` | dev | synthetic | 2,048 | `2786e9e741b992c538f42bbfde7951ecb32c88834045e162c5a68b7be57a220e` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `small-text-2k` |
| `synthetic/sparse-1m` | dev | repetitive | 1,048,576 | `45a115aa877a2921c40ef96d885f2909ffbac202da62d6bfdf2af43fe90b3ed3` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `sparse-1m` |
| `synthetic/text-256k` | dev | synthetic | 262,144 | `6b5188d004ed1d97e57403ac07fc8ccf1d570112417087e60fc568012c65a2cc` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `text-256k` |
| `synthetic/tiny-text-200` | heldout | tiny | 200 | `e8f6330260362a51a6a2a4c69c289f07daf9b5974591a0c8c22779a03d773e6a` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `tiny-text-200` |
| `synthetic/tiny-text-31` | dev | tiny | 31 | `4cd54e2327f719baef7d2ffc160e0d0485ee81c920352a2d6608895422f80689` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `tiny-text-31` |
| `synthetic/zeros-4m` | dev | repetitive | 4,194,304 | `bb9f8df61474d25e71fa00722318cd387396ca1736605e1248821cc0de3d3af8` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `zeros-4m` |
| `synthetic/zlib-json-256k` | dev | incompressible | 54,961 | `696dacf58309c57fda6c9ebad34cf6466a28780584aa9013b48993cec282751c` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `zlib-json-256k` |
| `synthetic/zlib-text-512k` | heldout | incompressible | 148,950 | `d280e7ae6f5dcd08363d95135bc6425c617aa30483a77d622164dca136794470` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `zlib-text-512k` |

### web

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `web/css/animate-4.1.1.min.css` | heldout | css | 71,750 | `5fbaeb9f8e25d7e0143bae61d4b1802c16ce7390b96ceb2d498b0d96ff4c853f` | Hippocratic-2.1 | animate.css 4.1.1 | https://cdn.jsdelivr.net/npm/animate.css@4.1.1/animate.min.css |
| `web/css/bootstrap-5.3.2.css` | dev | css | 280,813 | `5978588e5287e9749f8210b05b26c7b2d50705cfc7e7a6b07d6dc1d5fa52a90c` | MIT | bootstrap 5.3.2 | https://cdn.jsdelivr.net/npm/bootstrap@5.3.2/dist/css/bootstrap.css |
| `web/css/bootstrap-5.3.2.min.css` | dev | css | 232,948 | `3017df4a76db5f01c2b99b603d88b03106df13bcfe18e67b7c13c2341d3a67df` | MIT | bootstrap 5.3.2 | https://cdn.jsdelivr.net/npm/bootstrap@5.3.2/dist/css/bootstrap.min.css |
| `web/css/bulma-0.9.4.css` | heldout | css | 245,486 | `4780d2ab5bfcb54e7d1c9ccbc74d5a6fb3ca893c095db7536fa3462f1668de3b` | MIT | bulma 0.9.4 | https://cdn.jsdelivr.net/npm/bulma@0.9.4/css/bulma.css |
| `web/css/bulma-0.9.4.min.css` | heldout | css | 207,302 | `ad3a5d3b41d7042369ade00772eead0763e9839d79568fb91ad612b2734bcfef` | MIT | bulma 0.9.4 | https://cdn.jsdelivr.net/npm/bulma@0.9.4/css/bulma.min.css |
| `web/css/fontawesome-6.5.1.all.css` | dev | css | 140,798 | `b11c01424cba6c9b882cb71f7e8b9598fc6bbd03519f53f717e70b53f67af723` | CC BY 4.0 (icons), MIT (code) | fontawesome-free 6.5.1 | https://cdn.jsdelivr.net/npm/@fortawesome/fontawesome-free@6.5.1/css/all.css |
| `web/css/fontawesome-6.5.1.all.min.css` | dev | css | 102,641 | `c22cfb6520a7fdbb738632834019acf47c78b1279462c0eb4cb83bae83ecb5a7` | CC BY 4.0 (icons), MIT (code) | fontawesome-free 6.5.1 | https://cdn.jsdelivr.net/npm/@fortawesome/fontawesome-free@6.5.1/css/all.min.css |
| `web/css/foundation-6.8.1.min.css` | heldout | css | 136,326 | `4aaadf3d1b99da01265e079e57fe08e78a4f1c469fac62d2c8579b456f122a78` | MIT | foundation-sites 6.8.1 | https://cdn.jsdelivr.net/npm/foundation-sites@6.8.1/dist/css/foundation.min.css |
| `web/css/github-markdown-5.5.0.css` | dev | css | 28,316 | `f8748ea5a2067260000e2fe0bb4810893220720cd8132f9bd38e16d437943d91` | MIT | github-markdown-css 5.5.0 | https://cdn.jsdelivr.net/npm/github-markdown-css@5.5.0/github-markdown.css |
| `web/css/highlightjs-11.9.0.github.min.css` | dev | css | 1,309 | `3a9a5def8b9c311e5ae43abde85c63133185eed4f0d9f67fea4b00a8308cf066` | BSD-3-Clause | highlight.js 11.9.0 | https://cdn.jsdelivr.net/npm/highlight.js@11.9.0/styles/github.min.css |
| `web/css/leaflet-1.9.4.css` | heldout | css | 14,806 | `a7837102824184820dfa198d1ebcd109ff6d0ff9a2672a074b9a1b4d147d04c6` | BSD-2-Clause | leaflet 1.9.4 | https://cdn.jsdelivr.net/npm/leaflet@1.9.4/dist/leaflet.css |
| `web/css/normalize-8.0.1.css` | dev | css | 6,138 | `580818700724d42d7fcc4979b0197971fca1c6d2e0286769237a0ac897df5512` | MIT | normalize.css 8.0.1 | https://cdn.jsdelivr.net/npm/normalize.css@8.0.1/normalize.css |
| `web/css/pure-3.0.0.min.css` | heldout | css | 15,721 | `01757dff5e174cd963090a7bbb79f4d95222600202abca1c5e4735d6bbcc952c` | BSD-3-Clause | purecss 3.0.0 | https://cdn.jsdelivr.net/npm/purecss@3.0.0/build/pure-min.css |
| `web/css/tailwind-2.2.19.css` | heldout | css | 3,642,321 | `de305d923dde1f8559e7734bb1f01970af3a76efc844b94ca3c8488fea8da3f7` | MIT | tailwindcss 2.2.19 | https://cdn.jsdelivr.net/npm/tailwindcss@2.2.19/dist/tailwind.css |
| `web/css/tailwind-2.2.19.min.css` | heldout | css | 2,934,019 | `b6ad97402eddb903e7a5d7a73ee47a679204efbdda4521a391cbad9df509b932` | MIT | tailwindcss 2.2.19 | https://cdn.jsdelivr.net/npm/tailwindcss@2.2.19/dist/tailwind.min.css |
| `web/font/DejaVuSans-2.37.ttf` | heldout | font | 757,076 | `7da195a74c55bef988d0d48f9508bd5d849425c1770dba5d7bfc6ce9ed848954` | Bitstream Vera / public domain changes | dejavu-fonts-ttf 2.37.3 | https://cdn.jsdelivr.net/npm/dejavu-fonts-ttf@2.37.3/ttf/DejaVuSans.ttf |
| `web/font/DejaVuSerif-2.37.ttf` | heldout | font | 380,132 | `42d1edeb7952f31b1f96d767ed7030b08a39e0c372b0071641518864e2bffb51` | Bitstream Vera / public domain changes | dejavu-fonts-ttf 2.37.3 | https://cdn.jsdelivr.net/npm/dejavu-fonts-ttf@2.37.3/ttf/DejaVuSerif.ttf |
| `web/font/bootstrap-icons-1.11.3.woff` | heldout | font | 176,032 | `bb1de989b83970f6f4e54de1cd974c5cba55b73582da5e1b225a6d0edf029483` | MIT | bootstrap-icons 1.11.3 | https://cdn.jsdelivr.net/npm/bootstrap-icons@1.11.3/font/fonts/bootstrap-icons.woff |
| `web/font/bootstrap-icons-1.11.3.woff2` | heldout | font | 130,396 | `476adf42b40325098fcfa8b36ab3e769186bb4f6ce6a249753e2e1a9c22bf99e` | MIT (code), icons MIT | bootstrap-icons 1.11.3 | https://cdn.jsdelivr.net/npm/bootstrap-icons@1.11.3/font/fonts/bootstrap-icons.woff2 |
| `web/font/fa-solid-900-6.5.1.ttf` | dev | font | 419,720 | `fbbf06d7437aa30f3cd44c968380193545a8fc3eadfb7ad897bbb101eefec5a2` | OFL-1.1 | fontawesome-free 6.5.1 | https://cdn.jsdelivr.net/npm/@fortawesome/fontawesome-free@6.5.1/webfonts/fa-solid-900.ttf |
| `web/font/fa-solid-900-6.5.1.woff2` | dev | font | 156,496 | `9fc85f3a4544ab0d570c7f8f9bbb88db8d92c359b2707580ea8b07c75673eae2` | OFL-1.1 | fontawesome-free 6.5.1 | https://cdn.jsdelivr.net/npm/@fortawesome/fontawesome-free@6.5.1/webfonts/fa-solid-900.woff2 |
| `web/html/rfc7932-brotli.html` | dev | html | 419,498 | `8d66190a784704db205a6f8fafd9838bddd7cb54edf739ebcdc2fc52bbb45962` | IETF Trust (RFC text, redistribution allowed) | RFC 7932 | https://www.rfc-editor.org/rfc/rfc7932.html |
| `web/html/rfc8446-tls13.html` | heldout | html | 419,115 | `370ed8c0e6da22c8b8f4ad0230b6c12e6ec8ae807eca034220070828f25684fb` | IETF Trust | RFC 8446 | https://www.rfc-editor.org/rfc/rfc8446.html |
| `web/html/rfc9110-http-semantics.html` | dev | html | 1,187,554 | `d431760660ea44e130f6e919dab216df2d0b3a490567a98089267523368fe1e5` | IETF Trust | RFC 9110 | https://www.rfc-editor.org/rfc/rfc9110.html |
| `web/html/rfc9113-http2.html` | heldout | html | 444,603 | `df5a65a455e7060a7e23a361f7bd7ce7bca2685d246b687623ce2c7068d80d42` | IETF Trust | RFC 9113 | https://www.rfc-editor.org/rfc/rfc9113.html |
| `web/html/w3c-html401-rec-19991224.html` | dev | html | 54,609 | `1a9393902a9a1926c3aa34add33304b49e09a96439451f7957dd72b69d51c9e9` | W3C Document License | HTML 4.01 REC | https://www.w3.org/TR/1999/REC-html401-19991224/cover.html |
| `web/html/w3c-html5-rec-20141028-single-page.html` | heldout | html | 5,957,216 | `c31880c9bf3b94a13ee8338e3e87f05d585a3c87a9dcfa3f4cacc9d58588bdcc` | W3C Document License | HTML5 REC 2014-10-28 | https://www.w3.org/TR/2014/REC-html5-20141028/single-page.html |
| `web/html/wikipedia-Brotli-1180095248.html` | dev | html | 208,554 | `bb9e030c4cdab16569ef03a4978896ffdb8b273badf270a71bfeda3c444ae824` | CC BY-SA 4.0 (Wikipedia) | oldid 1180095248 | https://en.wikipedia.org/w/index.php?title=Brotli&oldid=1180095248 |
| `web/html/wikipedia-Einstein-1192295214.html` | heldout | html | 1,669,541 | `bffab9500ba9019d44beb382e656070361622474dc9ed7341dfbadd87fbf3149` | CC BY-SA 4.0 (Wikipedia) | oldid 1192295214 | https://en.wikipedia.org/w/index.php?title=Albert_Einstein&oldid=1192295214 |
| `web/html/wikipedia-Rust-1192796759.html` | dev | html | 930,388 | `1265b0ac2e6f072a3b3bb18d56fd38cd2fc55b2d49bcb3140cda63657e72a0f0` | CC BY-SA 4.0 (Wikipedia) | oldid 1192796759 | https://en.wikipedia.org/w/index.php?title=Rust_(programming_language)&oldid=1192796759 |
| `web/html/wikipedia-Tokyo-1192475684.html` | heldout | html | 1,421,427 | `d6d9d202b1e7fe55811f5e13a7b85c0cfab09d1f1d51e7bcbbb6e000e34407ca` | CC BY-SA 4.0 (Wikipedia) | oldid 1192475684 | https://en.wikipedia.org/w/index.php?title=Tokyo&oldid=1192475684 |
| `web/image/pillow-hopper.bmp` | dev | binary | 49,290 | `f1a94f3add0a2e54365dc94b51da099bd0de8289b955fc8304a8627b7b0d6aea` | HPND (Pillow) | Pillow 10.2.0 | https://cdn.jsdelivr.net/gh/python-pillow/Pillow@10.2.0/Tests/images/hopper.bmp |
| `web/image/pillow-hopper.jpg` | dev | binary | 6,412 | `ffe89a0ab0e94114e10777e7313d7fa83d634e34ebc2ea7479085cffa504c920` | HPND (Pillow) | Pillow 10.2.0 | https://cdn.jsdelivr.net/gh/python-pillow/Pillow@10.2.0/Tests/images/hopper.jpg |
| `web/image/pillow-hopper.png` | dev | binary | 30,605 | `dbdcb9a9f8ec2c54ff99e99636059bbd57194ed84e2cca5e53853aef293faf42` | HPND (Pillow) | Pillow 10.2.0 | https://cdn.jsdelivr.net/gh/python-pillow/Pillow@10.2.0/Tests/images/hopper.png |
| `web/image/pillow-hopper.tif` | dev | binary | 49,597 | `eec7740ad708ec31de3f64e9106de1123508d801ee96056eed30b0900d5ee1e1` | HPND (Pillow) | Pillow 10.2.0 | https://cdn.jsdelivr.net/gh/python-pillow/Pillow@10.2.0/Tests/images/hopper.tif |
| `web/js/alpine-3.13.5.min.js` | heldout | js | 43,838 | `ca057831ef9be3d8ee47e14078089fd2381dc7820b4bb7fbdb85a490f5b8f68c` | MIT | alpinejs 3.13.5 | https://cdn.jsdelivr.net/npm/alpinejs@3.13.5/dist/cdn.min.js |
| `web/js/angular-1.8.3.js` | heldout | js | 1,377,909 | `fdca889e76f55fdee7ab661920f37ce19233563bf7f4ac8120f8ebc2ac768768` | MIT | angular 1.8.3 | https://cdn.jsdelivr.net/npm/angular@1.8.3/angular.js |
| `web/js/angular-1.8.3.min.js` | heldout | js | 177,368 | `396dc1a03d6cc02e9c51a80246e0db53c5c8df9bd07287e3b51bce4a29dab355` | MIT | angular 1.8.3 | https://cdn.jsdelivr.net/npm/angular@1.8.3/angular.min.js |
| `web/js/axios-1.6.5.min.js` | heldout | js | 33,655 | `ad11a265acf7060a7d86dabc6ae0f3b32f135f096a6e35be748a001393d71541` | MIT | axios 1.6.5 | https://cdn.jsdelivr.net/npm/axios@1.6.5/dist/axios.min.js |
| `web/js/chart-4.4.1.umd.js` | heldout | js | 205,125 | `74401d738dd3e03ee5dfb3b6841210fe2c4ead8a960c4011ca4ba0b78a9fd8f3` | MIT | chart.js 4.4.1 | https://cdn.jsdelivr.net/npm/chart.js@4.4.1/dist/chart.umd.js |
| `web/js/d3-7.9.0.min.js` | dev | js | 279,706 | `f2094bbf6141b359722c4fe454eb6c4b0f0e42cc10cc7af921fc158fceb86539` | ISC | d3 7.9.0 | https://cdn.jsdelivr.net/npm/d3@7.9.0/dist/d3.min.js |
| `web/js/htmx-1.9.10.min.js` | heldout | js | 47,755 | `b3bdcf5c741897a53648b1207fff0469a0d61901429ba1f6e88f98ebd84e669e` | BSD-2-Clause | htmx 1.9.10 | https://cdn.jsdelivr.net/npm/htmx.org@1.9.10/dist/htmx.min.js |
| `web/js/jquery-3.7.1.js` | dev | js | 285,314 | `78a85aca2f0b110c29e0d2b137e09f0a1fb7a8e554b499f740d6744dc8962cfe` | MIT | jquery 3.7.1 | https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.js |
| `web/js/jquery-3.7.1.min.js` | dev | js | 87,533 | `fc9a93dd241f6b045cbff0481cf4e1901becd0e12fb45166a8f17f95823f0b1a` | MIT | jquery 3.7.1 | https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.min.js |
| `web/js/jquery-3.7.1.min.js.map` | dev | json | 134,755 | `cf74d51c62d299189989130ebb423b30453532fdc8988d8e2b71b1b9165a80b8` | MIT | jquery 3.7.1 sourcemap | https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.min.map |
| `web/js/lodash-4.17.21.js` | dev | js | 544,098 | `4c04561befdf653aef017a42ac5addf68ea943cdfca6bdee5ce04e04e8139f54` | MIT | lodash 4.17.21 | https://cdn.jsdelivr.net/npm/lodash@4.17.21/lodash.js |
| `web/js/lodash-4.17.21.min.js` | dev | js | 73,015 | `a9705dfc47c0763380d851ab1801be6f76019f6b67e40e9b873f8b4a0603f7a9` | MIT | lodash 4.17.21 | https://cdn.jsdelivr.net/npm/lodash@4.17.21/lodash.min.js |
| `web/js/marked-11.1.1.min.js` | dev | js | 35,141 | `f33a2d78362bde001670e3a29b01fd0dc16a7f9194d042a775af89270ab38b74` | MIT | marked 11.1.1 | https://cdn.jsdelivr.net/npm/marked@11.1.1/marked.min.js |
| `web/js/moment-2.30.1.js` | heldout | js | 176,435 | `7dc0a51c32dae143f2eade235145dfd6a7756388c0f0bf409fa373dd6c233629` | MIT | moment 2.30.1 | https://cdn.jsdelivr.net/npm/moment@2.30.1/moment.js |
| `web/js/moment-2.30.1.min.js` | heldout | js | 58,890 | `845c524969edd5b3af9aa6d8718d29fe92e8dbe25b955214a8e064a05a9a5027` | MIT | moment 2.30.1 | https://cdn.jsdelivr.net/npm/moment@2.30.1/min/moment.min.js |
| `web/js/plotly-2.29.1.min.js` | heldout | js | 3,618,851 | `84400fe2eb2b2b9f0cba130d450d5a1bc6fca83bb5c51529a981598ece579d9b` | MIT | plotly.js 2.29.1 | https://cdn.jsdelivr.net/npm/plotly.js-dist-min@2.29.1/plotly.min.js |
| `web/js/preact-10.19.3.min.js` | dev | js | 11,051 | `0151058efb28beb28bade5c6df5718ac9339b04f3afec5350627cdf5f2ef7153` | MIT | preact 10.19.3 | https://cdn.jsdelivr.net/npm/preact@10.19.3/dist/preact.min.js |
| `web/js/react-18.3.1.production.min.js` | dev | js | 10,751 | `d949f1c3687aedadcedac85261865f29b17cd273997e7f6b2bfc53b2f9d4c4dd` | MIT | react 18.3.1 | https://cdn.jsdelivr.net/npm/react@18.3.1/umd/react.production.min.js |
| `web/js/react-dom-18.3.1.development.js` | dev | js | 1,080,227 | `f9044a5e9c39db8bb1a204dff924e526ec0a621e695bb69de1035811be8709e4` | MIT | react-dom 18.3.1 | https://cdn.jsdelivr.net/npm/react-dom@18.3.1/umd/react-dom.development.js |
| `web/js/react-dom-18.3.1.production.min.js` | dev | js | 131,835 | `35f4f974f4b2bcd44da73963347f8952e341f83909e4498227d4e26b98f66f0d` | MIT | react-dom 18.3.1 | https://cdn.jsdelivr.net/npm/react-dom@18.3.1/umd/react-dom.production.min.js |
| `web/js/rxjs-7.8.1.umd.min.js` | heldout | js | 88,037 | `6508e15edacb9eb2c00b8d3fb8fe3022bef1ca1cdb705519524093d4659b3c23` | Apache-2.0 | rxjs 7.8.1 | https://cdn.jsdelivr.net/npm/rxjs@7.8.1/dist/bundles/rxjs.umd.min.js |
| `web/js/three-0.160.0.min.js` | heldout | js | 1,283,807 | `b2350ed1fdef4cbb22daffb337187e86f09652198f0d3a35a613d9ebe97b30f6` | MIT | three 0.160.0 (cjs build) | https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.cjs |
| `web/js/three-0.160.0.module.js` | heldout | js | 1,272,972 | `76dea8151bc9352aef3528b4262e249b2604f62543828328db978d060d61a495` | MIT | three 0.160.0 | https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.module.js |
| `web/js/typescript-5.3.3.js` | heldout | js | 9,020,119 | `a465a98e2fcb650a7b0d7ec63f3e15bc0eeb7e447e043bfa72c4109015d5e7c5` | Apache-2.0 | typescript 5.3.3 | https://cdn.jsdelivr.net/npm/typescript@5.3.3/lib/typescript.js |
| `web/js/vue-3.4.15.global.js` | dev | js | 517,474 | `fba0605e02708808ef97633e9e25e83784631b31f1b415851831e7356b389e7a` | MIT | vue 3.4.15 | https://cdn.jsdelivr.net/npm/vue@3.4.15/dist/vue.global.js |
| `web/js/vue-3.4.15.global.prod.js` | dev | js | 147,177 | `1aea8b723b68d845b83479badcb9b328a3c28dcdc3815b3327a821065d7970ea` | MIT | vue 3.4.15 | https://cdn.jsdelivr.net/npm/vue@3.4.15/dist/vue.global.prod.js |
| `web/json/cldr-en-numbers.json` | dev | json | 7,912 | `02576c13ca29e89e1f80731c3ecf7e5f04cbacfaa7d460ca70d06e043c4d66fb` | Unicode-3.0 | cldr-numbers-full 44.1.0 | https://cdn.jsdelivr.net/npm/cldr-numbers-full@44.1.0/main/en/numbers.json |
| `web/json/cldr-ja-dates.json` | heldout | json | 18,193 | `cbcf55d80f5c85c1784949748dae02ab7f9fa600bcb46b173ca7cdae8274e5fc` | Unicode-3.0 | cldr-dates-full 44.1.0 | https://cdn.jsdelivr.net/npm/cldr-dates-full@44.1.0/main/ja/ca-gregorian.json |
| `web/json/countries-mledoze.json` | dev | json | 1,245,358 | `96ec86aa63749ffa1e94be88781b0bcd309e4284d6bc06a0095594398a5e3d0f` | ODbL-1.0 | mledoze/countries v5.0 | https://cdn.jsdelivr.net/gh/mledoze/countries@v5.0/countries.json |
| `web/json/emoji-datasource-15.1.0.json` | heldout | json | 1,309,008 | `443fca4c62ed78bd37f6e878ae983d923685e2aeaeb388a72e7f12bdd34f2e1c` | MIT | emoji-datasource 15.1.0 | https://cdn.jsdelivr.net/npm/emoji-datasource@15.1.0/emoji.json |
| `web/json/tsconfig-schema.json` | heldout | json | 471,414 | `71ad60f305bfc680085c45e4b2fe2bad01dd8a9994ac7eb55f10b53dc37209bc` | Apache-2.0 | schemastore 9da00c2c | https://cdn.jsdelivr.net/gh/SchemaStore/schemastore@9da00c2cd21b6e56e386db06d98abacf894e7e65/src/schemas/json/tsconfig.json |
| `web/json/vega-airports.csv` | dev | text | 210,365 | `903c7169e6d558eefb95295fe2947ec8503135fbb855ea5c737cf4a90ea603ad` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/airports.csv |
| `web/json/vega-cars.json` | dev | json | 100,492 | `f686a53678b21f4231e2f6a5ba7ce5761d9d39204fccdea1caa29fb8c460e319` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/cars.json |
| `web/json/vega-flights-5k.json` | dev | json | 444,692 | `f0d901b06fea0b57e595880245916d59456bf3817acaff4a028b69813e0f8e79` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/flights-5k.json |
| `web/json/vega-movies.json` | dev | json | 1,399,981 | `e63c499759e3b07b49563e036f55290f87feb56def8703ec049ca305ab1523d3` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/movies.json |
| `web/json/vega-stocks.csv` | dev | text | 12,245 | `f9953ac6693e587476b4ebf2f0b00d9bb95371ca8c39da4cc6155077b3e417cd` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/stocks.csv |
| `web/json/vega-us-10m.json` | dev | json | 642,361 | `1f20340f18e02998937e1b086405ca6a16e6529e50af75d397452b695180164d` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/us-10m.json |
| `web/json/vuejs-core-3.4.15-package.json` | dev | json | 4,966 | `fd182e1ea66e5265d87c99603149a3c739df78b3f5705b77d8e4a4be04518adc` | MIT | vuejs/core 3.4.15 package.json | https://cdn.jsdelivr.net/gh/vuejs/core@v3.4.15/package.json |
| `web/json/world-atlas-2.0.2-countries-50m.json` | dev | json | 756,420 | `04342cdc1e3016bcd7db1630de95684d67b79fe3c8c460321e87aef469502394` | ISC (Natural Earth public domain) | world-atlas 2.0.2 | https://cdn.jsdelivr.net/npm/world-atlas@2.0.2/countries-50m.json |
| `web/json/world-atlas-2.0.2-land-110m.json` | dev | json | 55,207 | `ead5f68119c49a9250902e7da303bcb209341bbb8fefe7369a439b48b704658a` | ISC (Natural Earth public domain) | world-atlas 2.0.2 | https://cdn.jsdelivr.net/npm/world-atlas@2.0.2/land-110m.json |
| `web/src/cmake-3.28.1-Makefile.sh` | heldout | source | 65,899 | `a65b01d507fc785d7324b0df526ede5088bc161e1f67aba6ed0053367291c2ee` | BSD-3-Clause | CMake v3.28.1 | https://cdn.jsdelivr.net/gh/Kitware/CMake@v3.28.1/bootstrap |
| `web/src/cpython-3.12.1-unicodeobject.c` | dev | source | 456,830 | `282214a17d25ca312ca350e41c17b869f83e5c131275a5f19e70dfad3c011315` | PSF-2.0 | cpython v3.12.1 | https://cdn.jsdelivr.net/gh/python/cpython@v3.12.1/Objects/unicodeobject.c |
| `web/src/django-5.0.1-query.py` | dev | source | 105,466 | `b155ace14f5d92be0f9b88599ae1008ff69273299cab437404d51bfd74db33f2` | BSD-3-Clause | django 5.0.1 | https://cdn.jsdelivr.net/gh/django/django@5.0.1/django/db/models/query.py |
| `web/src/git-2.43.0-builtin-log.c` | heldout | source | 70,060 | `e578a50c82ae1c96636f25a540e9d412ae7ab402c27cf4c92b031c5da65d8700` | GPL-2.0-only | git v2.43.0 | https://cdn.jsdelivr.net/gh/git/git@v2.43.0/builtin/log.c |
| `web/src/go-1.21.5-net-http-server.go` | dev | source | 113,366 | `3298941b4a6e5e0b201bd35d3038ed32e653a24b0702e29a332269b383360402` | BSD-3-Clause | go 1.21.5 | https://cdn.jsdelivr.net/gh/golang/go@go1.21.5/src/net/http/server.go |
| `web/src/kubernetes-1.29.0-types.go` | heldout | source | 385,047 | `4b652af4400ec23f5be3bf476bfd41a4cbddc2126cf3802d06d5766edd738e16` | Apache-2.0 | kubernetes v1.29.0 | https://cdn.jsdelivr.net/gh/kubernetes/kubernetes@v1.29.0/staging/src/k8s.io/api/core/v1/types.go |
| `web/src/linux-6.7-sched-core.c` | dev | source | 314,127 | `b264bebb06317d58a201ed76cfa88b843f22581b4152bdaa06114aee471e64ab` | GPL-2.0-only | linux v6.7 | https://cdn.jsdelivr.net/gh/torvalds/linux@v6.7/kernel/sched/core.c |
| `web/src/nginx-1.25.3-ngx_http_core_module.c` | heldout | source | 146,003 | `11ca716bd02929103f54012cbc7a83afd1dd52daf6ec9398c0c82df5d267bdc9` | BSD-2-Clause | nginx 1.25.3 | https://cdn.jsdelivr.net/gh/nginx/nginx@release-1.25.3/src/http/ngx_http_core_module.c |
| `web/src/react-18.3.1-ReactFiberWorkLoop.new.js` | dev | source | 110,152 | `b30a78307fca132010ed30087a38d9b096b62a85343731e96f367ed679cd3b9e` | MIT | react v18.3.1 | https://cdn.jsdelivr.net/gh/facebook/react@v18.3.1/packages/react-reconciler/src/ReactFiberWorkLoop.new.js |
| `web/src/redis-7.2.4-server.c` | dev | source | 293,793 | `d3c10b575cfc0c11c316153a41cd3cbe47dcaa7579ee35cde79527a3e80c8f28` | BSD-3-Clause | redis 7.2.4 | https://cdn.jsdelivr.net/gh/redis/redis@7.2.4/src/server.c |
| `web/src/rust-1.75.0-str-mod.rs` | dev | source | 88,734 | `4f80b4f9c59d86742e48567a463b74c9d1c9df4487e45b750833f6600deec4d3` | MIT OR Apache-2.0 | rust 1.75.0 | https://cdn.jsdelivr.net/gh/rust-lang/rust@1.75.0/library/core/src/str/mod.rs |
| `web/src/spring-boot-3.2.1-SpringApplication.java` | heldout | source | 67,137 | `76173d6ad96a6794026d8b63ad97cf33999d187e7ca79cc876292c5477ba4bf1` | Apache-2.0 | spring-boot v3.2.1 | https://cdn.jsdelivr.net/gh/spring-projects/spring-boot@v3.2.1/spring-boot-project/spring-boot/src/main/java/org/springframework/boot/SpringApplication.java |
| `web/src/spring-boot-3.2.1-dependencies.gradle` | heldout | source | 34,204 | `88444230cd44573bceabc4ada69e343598c3fe0b88d067359760873bf05c20ff` | Apache-2.0 | spring-boot v3.2.1 | https://cdn.jsdelivr.net/gh/spring-projects/spring-boot@v3.2.1/spring-boot-project/spring-boot-dependencies/build.gradle |
| `web/src/tokio-1.35.1-runtime-builder.rs` | heldout | source | 47,556 | `ac68c8613d1f812472c7395eca24533ebfd369f63ffa0fcb1fbc6435eb4d0409` | MIT | tokio 1.35.1 | https://cdn.jsdelivr.net/gh/tokio-rs/tokio@tokio-1.35.1/tokio/src/runtime/builder.rs |
| `web/src/typescript-5.3.3-checker.ts` | heldout | source | 2,922,154 | `fcf33a0b86da70771200bae4905880961e0328d58731e6011d2087caaf211264` | Apache-2.0 | TypeScript v5.3.3 | https://cdn.jsdelivr.net/gh/microsoft/TypeScript@v5.3.3/src/compiler/checker.ts |
| `web/svg/bootstrap-icons-gear-fill.svg` | heldout | svg | 811 | `dca7ce68ef3e4ff59217393da7c8946ac8be1925d3e4d6adea1d2638fab85db8` | MIT | bootstrap-icons 1.11.3 | https://cdn.jsdelivr.net/npm/bootstrap-icons@1.11.3/icons/gear-fill.svg |
| `web/svg/bootstrap-icons-github.svg` | heldout | svg | 708 | `419c5de58f4bfeb06ed2e15e475965bd39cfb040d1c8627eed00bcba5f59ae96` | MIT | bootstrap-icons 1.11.3 | https://cdn.jsdelivr.net/npm/bootstrap-icons@1.11.3/icons/github.svg |
| `web/svg/feather-sprite-4.29.1.svg` | heldout | svg | 60,319 | `5478cc25083cf305daf4269e62b28684db722b4c5d778ef30aac1221afa1c68f` | MIT | feather-icons 4.29.1 | https://cdn.jsdelivr.net/npm/feather-icons@4.29.1/dist/feather-sprite.svg |
| `web/svg/ghostscript-tiger.svg` | dev | svg | 68,630 | `5211e169283f43ab8ad7ea7998d917d5fbb3c568ac85c1a0217e86792822684d` | GPL / public domain (Wikimedia Commons) | commons file | https://upload.wikimedia.org/wikipedia/commons/f/fd/Ghostscript_Tiger.svg |
| `web/svg/mdi-rocket-launch-7.4.47.svg` | dev | svg | 785 | `9d74afce10d849ebca9831c1005329b8ed7d6e6ce475e662ef612ac5f61de723` | Apache-2.0 | @mdi/svg 7.4.47 | https://cdn.jsdelivr.net/npm/@mdi/svg@7.4.47/svg/rocket-launch.svg |
| `web/svg/mdi-sprite-7.4.47-account.svg` | dev | svg | 357 | `7d26790a8e0cb4f7ed7c0d6e5dab486eba1afdb484b92b614fc752f3fda93fb3` | Apache-2.0 | @mdi/svg 7.4.47 | https://cdn.jsdelivr.net/npm/@mdi/svg@7.4.47/svg/account-circle.svg |
| `web/svg/usa-states.svg` | dev | svg | 58,766 | `2279580797b53481b29fc168145129db926c21f91d4bc6d82c04e9801bdf932f` | public domain (Wikimedia Commons) | commons file | https://upload.wikimedia.org/wikipedia/commons/1/1a/Blank_US_Map_%28states_only%29.svg |
| `web/svg/world-map-blank-borderless.svg` | dev | svg | 392,928 | `5bafe606c8706bf10e896af15e6bd0f68b2100ad50413a032600a2121700cd86` | CC BY-SA / public domain (Wikimedia Commons) | commons file | https://upload.wikimedia.org/wikipedia/commons/e/ec/World_map_blank_without_borders.svg |
| `web/svg/world-map-low-res.svg` | heldout | svg | 84,823 | `697f94bdc76a095a6f000014436e3a847324d2fc20358ffd795ba40eaf190de6` | CC BY-SA / public domain (Wikimedia Commons) | commons file | https://upload.wikimedia.org/wikipedia/commons/8/80/World_map_-_low_resolution.svg |
| `web/text/Blocks-15.1.0.txt` | dev | text | 10,995 | `443ee0524a775bf021777c296f5b591b5611c8aef6bc922887d27b0bc13892b5` | Unicode-3.0 | UCD 15.1.0 | https://www.unicode.org/Public/15.1.0/ucd/Blocks.txt |
| `web/text/PropList-15.1.0.txt` | dev | text | 136,397 | `05672956317b6296bc2ec3d6cef1f6452b57ff4f2efc6dc55b0a19277d5fcfd1` | Unicode-3.0 | UCD 15.1.0 | https://www.unicode.org/Public/15.1.0/ucd/PropList.txt |
| `web/text/Scripts-15.1.0.txt` | dev | text | 184,280 | `0eacb65169ae6eb1d399cd70826b3da15fff19f6f586eecf819b70c83b1d9b32` | Unicode-3.0 | UCD 15.1.0 | https://www.unicode.org/Public/15.1.0/ucd/Scripts.txt |
| `web/text/UnicodeData-15.1.0.txt` | dev | text | 1,914,200 | `2fc713e6a31a87c4850a37fe2caffa4218180fadb5de86b43a143ddb4581fb86` | Unicode-3.0 | UCD 15.1.0 | https://www.unicode.org/Public/15.1.0/ucd/UnicodeData.txt |
| `web/wasm/brotli-wasm-2.0.1_bg.wasm` | dev | wasm | 1,379,304 | `4e52ed8a8acdcaaa2314651a94db757c15498323bc368267c2c2ddab3dd3fdae` | MIT/Apache-2.0 | brotli-wasm 2.0.1 | https://cdn.jsdelivr.net/npm/brotli-wasm@2.0.1/pkg.web/brotli_wasm_bg.wasm |
| `web/wasm/draco-decoder-0.160.0.wasm` | heldout | wasm | 285,747 | `c55a594e8ffd18426d36b27fea9618af3df5e173640a3e56d46f09d76f0574f2` | Apache-2.0 | three 0.160.0 draco | https://cdn.jsdelivr.net/npm/three@0.160.0/examples/jsm/libs/draco/draco_decoder.wasm |
| `web/wasm/esbuild-0.19.11.wasm` | heldout | wasm | 11,449,260 | `dfb063fc449aa6644c45de214e973295ec41722544a89b28662ef8f595ec3f1b` | MIT | esbuild-wasm 0.19.11 | https://cdn.jsdelivr.net/npm/esbuild-wasm@0.19.11/esbuild.wasm |
| `web/wasm/ffmpeg-core-0.12.6.wasm` | heldout | wasm | 32,129,114 | `2390efa7fb66e7e42dbae15427571a5ffc96b829480904c30f471f0a78967f61` | GPL-2.0-or-later (ffmpeg core) | @ffmpeg/core 0.12.6 | https://cdn.jsdelivr.net/npm/@ffmpeg/core@0.12.6/dist/umd/ffmpeg-core.wasm |
| `web/wasm/pyodide-0.25.0.asm.wasm` | dev | wasm | 9,002,149 | `3694754429c57aff83cf3f8592d83085e8e5edd7ed52e97fbb9ff9065d698ef4` | MPL-2.0 | pyodide 0.25.0 | https://cdn.jsdelivr.net/npm/pyodide@0.25.0/pyodide.asm.wasm |
| `web/wasm/sql-wasm-1.10.2.wasm` | dev | wasm | 654,690 | `4c1c978826062f7b1bb6cc811503863b01415175d0e6dd9ce8a30a81a02c0afb` | MIT | sql.js 1.10.2 | https://cdn.jsdelivr.net/npm/sql.js@1.10.2/dist/sql-wasm.wasm |
| `web/wasm/swc-wasm-web-1.3.101.wasm` | heldout | wasm | 19,192,780 | `e76bb768f58ec206283b6c4e97ab605fbff96d5832755e0f74270da9aaa28077` | Apache-2.0 | @swc/wasm-web 1.3.101 | https://cdn.jsdelivr.net/npm/@swc/wasm-web@1.3.101/wasm-web_bg.wasm |
| `web/xml/XMLSchema-2001.xsd` | dev | xml | 87,677 | `e767a159c179bd6e4dc2bac2a63a62f50cbd027ec19d6b5cc9eb1c2f33e0cb2e` | W3C Software and Document License | XMLSchema 2001 | https://www.w3.org/2001/XMLSchema.xsd |
| `web/xml/android-strings.xml` | heldout | xml | 483,491 | `eb266bd24db3d64da089a206ece7a195921684af0ab298dd913af2562dbd742c` | Apache-2.0 | AOSP android-14.0.0_r1 | https://cdn.jsdelivr.net/gh/android/platform_frameworks_base@android-14.0.0_r1/core/res/res/values/strings.xml |
| `web/xml/cldr-de-44.xml` | dev | xml | 559,067 | `92d3b7016a5748ff15e2b191df299cfa2bba4ac1460160add75762c9fb78fa95` | Unicode-3.0 | cldr release-44 | https://cdn.jsdelivr.net/gh/unicode-org/cldr@release-44/common/main/de.xml |
| `web/xml/cldr-en-44.xml` | dev | xml | 428,697 | `a3704931c207230fc5571b076f9a2e2eaf0d4d649519c8752fa303791d3b8d4b` | Unicode-3.0 | cldr release-44 | https://cdn.jsdelivr.net/gh/unicode-org/cldr@release-44/common/main/en.xml |
| `web/xml/cldr-ja-44.xml` | dev | xml | 512,699 | `47a21cb797ab7ebb89193e6a28284b35665660e783281e4867865b887545be05` | Unicode-3.0 | cldr release-44 | https://cdn.jsdelivr.net/gh/unicode-org/cldr@release-44/common/main/ja.xml |
| `web/xml/rec-xml-20081126.xml` | heldout | xml | 211,502 | `9f54011039f9a0e5f5629f4312c1e106ebe897707759a1d9ddee9dacf2fcc17a` | W3C Document License | REC-xml 20081126 | https://www.w3.org/TR/2008/REC-xml-20081126/REC-xml-20081126.xml |
| `web/xml/xhtml1-strict.dtd` | heldout | xml | 25,472 | `c477851fac23a922dcfdbde97d2f8c3cdc6dbf3e5abc298b31b6601369e71d40` | W3C Software and Document License | XHTML 1.0 strict DTD | https://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd |
