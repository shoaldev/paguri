<p align="center"><img src="assets/brand/paguri-app-icon.svg" width="96" alt=""></p>
<h1 align="center">Paguri</h1>

Paguri signs in to AWS and gives your tools temporary credentials: start a session, and the AWS CLI,
Terraform, sops or kustomize can use its named profile. It works like Leapp, is written in Rust on
[GPUI](https://github.com/zed-industries/gpui) through
[GPUI Kit](https://github.com/longbridge/gpui-kit), and belongs to the same family as
[Coris](https://github.com/corisdev/coris).

**Status:** specified, not built yet. The order of work is in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#milestones).

The name comes from *Pagurus*, the hermit crab, which borrows a shell and moves to another.

## First version

AWS Single Sign-On, IAM Role Chained and IAM User with MFA; named profiles; the credentials file or
`credential_process`; the web console; a tray menu. macOS, Windows and Linux.

Not in it: Azure, GCP, IAM Role Federated (SAML), LocalStack, SSM sessions, plugins, team
workspaces, importing from Leapp, and the AWS China and GovCloud partitions.

## Working on it

- [CLAUDE.md](CLAUDE.md): how coding agents work here
- [CONTRIBUTING.md](CONTRIBUTING.md): commits and branches; run `git config core.hooksPath .githooks` once
- [Constitution](.specify/memory/constitution.md): the rules every change keeps
- [Specs](specs/): one folder per milestone, made with [Spec Kit](https://github.com/github/spec-kit)
- Design: `corisdev/paguri-design`, as a sibling checkout

## License

[Apache-2.0](LICENSE). AWS is a trademark of Amazon.com, Inc. or its affiliates. Paguri is not
affiliated with Amazon or with Leapp.
