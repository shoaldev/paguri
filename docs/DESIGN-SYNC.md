# Keeping specs in step with the design

The interface is designed in a separate repository, `corisdev/paguri-design`, expected as a sibling
checkout at `../paguri-design`. Specs that implement a screen record which design commit they were
written against, in a **Design reference** line near the top of `spec.md`:

    **Design reference**: `../paguri-design` at `5d8fe10`. `screens/Main.html`

`screens/*.html` open in a browser; `exports/*.png` are the same screens as images.

## When the design changes

1. `git -C ../paguri-design pull`
2. Read `../paguri-design/CHANGELOG.md` from the top down to the commit recorded in the spec.
3. For each entry that names a screen the spec uses, look at what changed:
   `git -C ../paguri-design diff <recorded commit>..HEAD -- screens/<Screen>.html`
4. Update the spec first, then the code, then the spec's Design reference.
5. If a design change affects no existing spec, write a new one for it.

## What the design decides and what it does not

The design decides layout, sizes, colors, type, wording of labels, and which interactions exist.
It does not decide data models, crate boundaries or behavior under failure; those come from the spec
and `docs/ARCHITECTURE.md`. Sample data in the screens (accounts, roles, profiles) is illustrative.
