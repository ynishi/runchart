# The books

A change to runchart goes through the documents under `books/` in the
order below. The declaration is `.whyshelf/books.toml`; `whyshelf guide write`
says how to write a document. [CONTRIBUTING.md](CONTRIBUTING.md#verification)
says which recipe runs which check.

```text
issue
  -> A  intake      F (with `issues`), REQ grounds F, DEC serves REQ,
                    V checks DEC; all pending; `whyshelf check` clean;
                    commit the documents first
  -> maintainer approves F, REQ, DEC
  -> B  implement   inside the approved DEC; the commits carry
                    `Whyshelf-Within` and `Refs`
  -> C  verify      name the files under the V's `tests`;
                    `whyshelf stale` is empty
  -> maintainer approves V
  -> D  `just pre-push`, the same gate as CI
  -> E  pull request, CI, merge, close the issue
```

- **Intake (A).** The documents are written pending. A finding lists in
  `issues` each issue that works on it, as `#<n>`. One issue may need several
  decisions. An issue that existing documents already meet names them and adds
  its number to the finding's `issues`, which makes that finding's approval
  stale; the maintainer approves it again.
- **Implement (B).** A commit names the documents its change is within with a
  `Whyshelf-Within: <doc>, <doc>` trailer, and the issue with a `Refs #<n>` line.
  The gate reads these lines over all the commits of the branch together, so
  write them on every commit: a commit without them is not refused when another
  commit of the branch has them. The issue must be open, and a finding of the named documents, of what they
  stand on, or of the verifications that check a decision among them, must list
  it in `issues`. Every document of that chain must be approved and hold.
- **Verify (C).** A verification names in `tests` the tests it runs or, for
  `method = "review"`, the source it reads. The files that a verification is
  expected to name are the cover of `verification.tests` in
  `.whyshelf/books.toml`. `whyshelf check` lists a file of the cover that no
  verification names as a warning, and the gate fails a change to such a file:
  name it in a verification first. A change to a file that another verification
  names names that verification too and has it approved again.
- **Main** is entered only by a pull request. On a push, CI checks the pushed
  range as a tree; the ties to documents and to an issue are checked on the pull
  request. Which events get which checks is decided in `branch` mode of
  `scripts/books-gate.sh`, the one place that does.

A change that touches only paths that need no document needs no trailer. The
paths are `NO_DOCUMENT_PATHS` at the top of `scripts/books-gate.sh`, the one
place that lists them.

A file of the cover that cannot be named yet is exempted by the maintainer,
which is a record in `.whyshelf/ledger/`:
`whyshelf judge exempt --artifact <file> --from verification.tests --reason '<why>'`.
The exemption survives edits of the file and is reported as no longer needed once
a verification names it. The gate fails a change to an exempt file until a
verification names it, because no document reaches it and the trailer cannot
say what the change touches.

## Approval

The maintainer approves, exempts and withdraws. An agent that the maintainer has
put in charge of a whole issue may run the approval command in the maintainer's
name, with `--ran-by <agent>`, and only when the document is as the issue and
the settled decisions say; anything outside that goes to the maintainer. The
agent that implements, and its sub agents, never approve. Approve a document only
once it was read, with a reason that says why it holds.
