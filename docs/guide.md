# Review guide

A review guide is a file an agent writes about its change: the order in which the change should be
read, step by step.
The built-in agent action *Write review guide* of a pull request, or any agent or skill that follows
this document, writes the file.

## What the tab shows

The [Changes tab](../site/guide/changes.md#review-guide) reads the file whenever it reads the changes.
With a valid guide, also a stale one, a switch **Files** / **Guide** shows above the file list.
**Guide** shows the summary, the source and the steps with their references in place of the file list, and below them the changed files no reference names.
A reference to a file that is not in the change list is disabled.
A reference opens the diff of its file at its `line` (with **All files** only at the section of the file).
A stale or invalid file is noted above the diff.

Each step has a button **Mark viewed**, which reads **Viewed** once pressed and removes the mark when pressed again; the head of the list counts the viewed steps.
The marks are kept per worktree directory in the local storage of the app.
`changes_guide` answers a fingerprint of each referenced file in the working tree: the SHA-256 of its content (of the target of a symlink, which is not followed), `size:<bytes>` above 1 MiB, nothing for a file that does not exist or lies behind a symlinked directory.
A mark is dropped when a later read shows another fingerprint for a file of its step: the file was edited, created or deleted.
It survives a rewritten guide while a step with the same title and the same files is in it; the mark of a step that is gone is removed.
Without a guide file the marks of the directory are removed; an invalid file removes none.

## File

`<worktree>/.agents/state/guide.json`, schema: [`guide.schema.json`](guide.schema.json).
The command `changes_guide` reads it from the worktree; poimen never writes, creates or deletes it.
The file must be a regular file below the real directories `.agents` and `state` (symlinks are not
followed) and at most 1 MiB.

```json
{
  "version": 1,
  "sha": "0123456789abcdef0123456789abcdef01234567",
  "source": "write-review-guide",
  "summary": "Adds a schema for the review guide and uses it in two source files.",
  "steps": [
    {
      "title": "The format",
      "text": "Start with the schema: it names every field and its limit.\nThe code follows it.",
      "refs": [
        {
          "file": "docs/guide.schema.json"
        },
        {
          "file": "src/a.ts",
          "line": 12,
          "endLine": 40
        }
      ]
    },
    {
      "title": "The caller",
      "text": "Then see where the value is used.",
      "refs": [
        {
          "file": "src/b.ts",
          "line": 3
        }
      ]
    }
  ]
}
```

## Fields

Lengths count characters, not bytes.
Unknown fields make the file invalid.

Top level (all required):

- `version`: `1`.
- `sha`: the reviewed commit, full or abbreviated, 7 to 64 hexadecimal digits.
- `source`: text naming who made the guide, at most 100 characters.
- `summary`: what the change does, 1 to 2000 characters, not blank.
- `steps`: 1 to 100 entries, in reading order.

A step (all required):

- `title`: 1 to 120 characters, not blank, one line.
- `text`: 1 to 2000 characters, not blank.
- `refs`: 1 to 20 references.

A reference:

- `file`: path relative to the repository root, `/` as separator. Required, not empty, and every
  segment is a normal name: no leading `/`, no drive prefix, no `.` and no `..` segment.
- `line`: first line (1-based, new side of the diff). Optional.
- `endLine`: last line of a range, not before `line`. Optional, needs `line`.

That the referenced files and lines exist is not checked.

## Plain text

`summary`, `title` and `text` are plain text.
poimen shows them as written, renders no Markdown and no HTML and makes no URL a link.
The format has no field for an image.

## Invalid and stale files

- Without the file, or when `.agents` or `state` is not a real directory, the answer is `none`.
- When the file does not parse, breaks a rule, is a symlink or is larger than 1 MiB, the answer is
  `invalid` with the error.
- Otherwise the answer is `ok` with the guide, `head` (`HEAD` of the worktree) and `stale`: `sha`
  is not `HEAD` (compared as prefixes).
