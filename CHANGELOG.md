# Changelog

All notable changes to Paguri are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/). Entries are generated from commit
messages by [git-cliff](https://git-cliff.org); see CONTRIBUTING.md.

## [0.1.0-alpha.3] - 2026-12-28

### Features

- Install new versions on macos and linux (014) ([`3a2f958`](https://github.com/shoaldev/paguri/commit/3a2f9583cf5bf07f5b7727577d76899dd6320811))

### Specifications

- **spec:** Plan the automatic updates (014) ([`3a9a0dc`](https://github.com/shoaldev/paguri/commit/3a9a0dc9ebdbf4610f9c48432c2a4988bcc110a9))

### Build

- **deps:** Accept the zbus advisory until its fix can be used ([`f444816`](https://github.com/shoaldev/paguri/commit/f44481630cfd00ac0c451218a22b6233d2a777c3))
## [0.1.0-alpha.2] - 2026-12-26

### Bug fixes

- **ui:** Line up the name aws in the table and sidebar (011) (#5) ([`5139e81`](https://github.com/shoaldev/paguri/commit/5139e8155ca229c71412ac613d7010fb4bab503d))

### Documentation

- Say that the first alpha is out (011) ([`6bf5209`](https://github.com/shoaldev/paguri/commit/6bf520937da7e0415a376d031a356834125f7aa0))
- Add the home page and the docs (013) (#4) ([`bdf4fbe`](https://github.com/shoaldev/paguri/commit/bdf4fbe1d0d74bd5ef427ea3be483883379097d4))
## [0.1.0-alpha.1] - 2026-12-25

### Features

- Keep sessions and write their keys to the aws files (002) (#3) ([`a3141c9`](https://github.com/shoaldev/paguri/commit/a3141c98d242c677f78b7b14509bb35bc61b467f))
- Sign in with aws single sign-on and get role keys (003) ([`fcc9d21`](https://github.com/shoaldev/paguri/commit/fcc9d2165d122ebf74900295f5f10321f8271c46))
- Show the sessions in a window (004) ([`0097c25`](https://github.com/shoaldev/paguri/commit/0097c25e63d3622ff32a47c8191c75c7a585b714))
- Add and sync integrations in the window (005) ([`508c9d6`](https://github.com/shoaldev/paguri/commit/508c9d6ae697c4dd778c9aea17fae0adc145f4ba))
- Change named profiles and regions, and add options (006) ([`3399842`](https://github.com/shoaldev/paguri/commit/3399842fdf7ead2f1030e2d47b4e93d0bb267394))
- Log in with saml for iam role federated sessions (012) ([`da3de3d`](https://github.com/shoaldev/paguri/commit/da3de3d3f7d6e4fdbe9c12a4dc9ae562814d4db3))
- Close the login window when the login is done (012) ([`7c84ffb`](https://github.com/shoaldev/paguri/commit/7c84ffbabf4ec67644134257bbeaf8383f950265))
- Add iam role chained and iam user sessions (007) ([`a4dd308`](https://github.com/shoaldev/paguri/commit/a4dd308dcb501029399b759f1596f3f45a133076))
- Keep running in the tray, through sleep and outages (008) ([`d60415b`](https://github.com/shoaldev/paguri/commit/d60415b7c0f6d05e566e7056c3469c2f466211df))
- Hand out keys through credential_process (009) ([`7f21499`](https://github.com/shoaldev/paguri/commit/7f21499968acfb671f8399281a220d47f5ae951d))
- Open the web console, copy, filter and hide columns (010) ([`9dbc42e`](https://github.com/shoaldev/paguri/commit/9dbc42e5db0c690f8c07690a3af35db01defe37d))
- Tell of new versions and erase what is kept (011) ([`699cfa5`](https://github.com/shoaldev/paguri/commit/699cfa56858025383be2a108113b2ccefb677a42))

### Bug fixes

- **ui:** Build the tray icon on windows and linux (008) ([`4dffde0`](https://github.com/shoaldev/paguri/commit/4dffde0c43f0130345a9a88179c5a06e97c3bb93))
- **aws:** Say that aws is busy when a sync runs long (008) ([`f4f0a11`](https://github.com/shoaldev/paguri/commit/f4f0a1179d389839df0a165b5cab8f5ec9bd98a3))
- **service:** Lock the file of the only copy on windows (008) ([`755879f`](https://github.com/shoaldev/paguri/commit/755879f1d3b112bc06f08b68d72372361a5bb19d))

### Specifications

- **spec:** Specify the first version (001-011) ([`53c4c28`](https://github.com/shoaldev/paguri/commit/53c4c28563ab7934715232d2c0095f64a4c5c364))
- **spec:** Try the interface, tray and keychain (001) (#1) ([`d450bad`](https://github.com/shoaldev/paguri/commit/d450badab613fed069df1cb1ec32c7c346d90b20))
- **spec:** Specify iam role federated and put it first (012) ([`3a73b09`](https://github.com/shoaldev/paguri/commit/3a73b095a8496ed090591a2bdc52c3b1e6e03c6e))
- **spec:** Plan chained and iam user sessions (007) ([`7d944a8`](https://github.com/shoaldev/paguri/commit/7d944a8b75faa175ba77238a99c6b0928bc26da6))
- **spec:** Plan the tray and running in the background (008) ([`b3d45ef`](https://github.com/shoaldev/paguri/commit/b3d45efc2ed67dee3ecdc57d096d4014f5bd5db6))
- **spec:** Tick the checks on the three systems (008) ([`2b436b6`](https://github.com/shoaldev/paguri/commit/2b436b6a1023bb0c6499110cebb074ec840eda9f))
- **spec:** Plan the credential process method (009) ([`42a87dd`](https://github.com/shoaldev/paguri/commit/42a87dd3db1d580d85079eae0598bac437c9edf4))
- **spec:** Plan the session tools (010) ([`d57bcd3`](https://github.com/shoaldev/paguri/commit/d57bcd3cf4d99c9c721f080fc88a663cf69fe363))
- **spec:** Tick the checks by hand and in ci (010) ([`d845b12`](https://github.com/shoaldev/paguri/commit/d845b124f2d4e5097d5804ff53b78104a5500505))
- **spec:** Plan the first release (011) ([`54664f7`](https://github.com/shoaldev/paguri/commit/54664f744a9c3fe093bfed0ff536d66d93ea83b0))

### Documentation

- Add the constitution, architecture and working rules ([`25d9cbe`](https://github.com/shoaldev/paguri/commit/25d9cbea0b0c51b7289ffba29b2b56067dccfd46))

### Build

- **release:** Package and publish from a tag (011) ([`c35cef4`](https://github.com/shoaldev/paguri/commit/c35cef4a25662760551e1389278cccec2e553b20))

### CI

- Build without debug info (008) ([`168f3e5`](https://github.com/shoaldev/paguri/commit/168f3e538fc00ad52bec617b3e169b739ac36921))

### Miscellaneous

- Set up spec kit 1.5.1 for claude ([`5d78a0c`](https://github.com/shoaldev/paguri/commit/5d78a0c6549a448d26b550e360decec08573f6c3))

