# Keeping specs in step with the design

The interface is designed in the folder `paguri/` of a separate repository, `shoaldev/shoal-design`,
expected as a sibling checkout at `../shoal-design`. Specs that implement a screen record which design commit they were
written against, in a **Design reference** line near the top of `spec.md`:

    **Design reference**: `../shoal-design` at `d9727a1`. `paguri/screens/Main.html`

`paguri/screens/*.html` open in a browser; `paguri/exports/*.png` are the same screens as images.

Specs 001 and 002 name `../paguri-design` at `5d8fe10`, the repository the design was in until
2026-12-23. The commit is the same one in `shoal-design`, with paths that have no `paguri/` in front.

## When the design changes

1. `git -C ../shoal-design pull`
2. Read `../shoal-design/paguri/CHANGELOG.md` from the top down to the commit recorded in the spec.
3. For each entry that names a screen the spec uses, look at what changed:
   `git -C ../shoal-design diff <recorded commit>..HEAD -- paguri/screens/<Screen>.html`
4. Update the spec first, then the code, then the spec's Design reference.
5. If a design change affects no existing spec, write a new one for it.

## What the design decides and what it does not

The design decides layout, sizes, colors, type, wording of labels, and which interactions exist.
It does not decide data models, crate boundaries or behavior under failure; those come from the spec
and `docs/ARCHITECTURE.md`. Sample data in the screens (accounts, roles, profiles) is illustrative.
