# Implementation Plan: Web site

**Branch**: `docs/013-website` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

## Summary

`site/` starts from the site of Coris: TanStack Start and Fumadocs, rendered to files at build time. Only the
home page, the brand and the docs differ.

## Decisions

- **The versions of Coris**, with its lock file. What is learned there, such as the plugin in `vite.config.ts` for data under a base path, holds here.
- **A copy, not a shared package**: about 300 lines of frame. A package needs a third user first.
- **Icons** come from `crates/paguri_ui/assets/icons`, the files the app draws.
- **Fonts** are part of the build, so no other host is asked.
- `pages.yml` replaces the whole site at each deployment, so the build puts `install.sh` beside the pages.

## Constitution Check

No crate changes. V (honest about itself): the site says alpha, not reviewed, not signed. The others do not apply.
