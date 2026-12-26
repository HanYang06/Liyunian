---
name: liyunian-docs
description: Authoring and maintaining documents in the Liyunian repository (docs/, design documents, guides, and anything destined for the knowledge base). Use this whenever writing, editing, reviewing, or restructuring documentation in this project — including requests to "update the design doc", "write this down", "add a note", or "tidy the docs" — and whenever a doc edit is about to add version numbers, changelogs, status headers, "what changed" sections, or development history. It keeps result documents as narrative descriptions of current truth and sends process to its own records.
---

# Liyunian Docs

Documents in this repository are meant to become a knowledge base. A knowledge base is read by someone who wants to understand how things are now; it is not a log of how they got there. This skill records the house rules for keeping the two separate and for writing result documents as descriptions rather than as rules, tickets, or changelogs.

This is a living skill. The principles below are the durable part; examples and mechanics may change as the project evolves.

## Voice belongs to the artifact

This skill is an instruction set; it speaks in the imperative, telling an agent what to do and what to avoid. Result documents are not instruction sets: they speak about the design in the indicative and mostly in descriptive prose. Each artifact keeps its own voice — do not copy the skill's imperative tone into the knowledge base, and do not carry a design document's descriptive tone into instructions.

## Two genres, never mixed

**Result documents** state what is true now: a design, a system, an architecture, an idea, a set of rules, a plan. They are the knowledge base itself. A reader opens one to learn what the thing is and how it works today.

**Process records** state what happened over time: a decision and the alternatives weighed, an investigation and its evidence, a change and why it was made, a proposal, a meeting. A reader opens one to learn how or why something came to be. A process record is its own note in the knowledge base — separate from result-document notes, and never a section appended to one — and it is dated.

Result documents are always the current truth and may be edited indefinitely. When the design changes, the result document is rewritten so it describes the new design. It never becomes a record of the change. Process that is worth keeping goes into a process record; the result document keeps only the outcome.

Recording process inside a result document is a category error, not a formatting preference. It is also self-defeating: the moment a document carries its own history, it contains things that are no longer true, and readers can no longer take it at face value.

### What this rules out in a result document

- version numbers, status labels, update dates, document IDs or author lines in the body
- changelogs, revision notes, "what changed", "previously..." or "this version removes..." passages
- the story of a decision — options, meetings, dates of deliberation (link to the process record instead)
- process language: "we decided", "this task", "TODO", "pending review", "acceptance checklist", "next steps"
- references to the writing itself: "this document describes...", "this section covers..."

These things are not banned from the project; they belong elsewhere. Git history is the record of when and by whom something changed. Process records are the record of why. Result documents are the record of what is.

## Grammar of a result document

A result document is narrative: it describes something. Its grammatical subject is the thing being described — the design, the component, the rule, the idea — not the author, the reader, the document, or the process of producing it. If a sentence's subject is "this document", "we", "you" or "this change", it is likely the wrong genre or the wrong voice.

- **Indicative, not imperative.** State how things are: "A token is a typed handle, not a value." "The snapshot is sealed before it is used." Not "You must...", "Never...", "Do not...". When a constraint is real, it is a property of the design: "A page cannot receive a raw color.", not a command to a developer.
- **Present tense.** The document describes the design as it is now. It may describe intended or not-yet-built design, but it still states that intent as fact about the design, not as a promise about the future or a note about the writing.
- **Third person.** Keep we, you and I out. The reader is learning, not being instructed.
- **Prose carries the reasoning.** Paragraphs move from a claim to its explanation to its consequence or example. Lists, tables and code blocks are for content that is genuinely enumerable or is a reference — token names, sizes, mappings, states, examples. A page that is only bullet fragments is an outline, not a document.
- **Concrete subjects.** Name the thing instead of relying on it, this, that and internal shorthand the reader does not share.
- **No meta-discourse.** The title names the subject; the first paragraph starts describing it. Do not announce the document, its scope, its status or its intended audience.
- **Constraints read as consequences.** Explain why the rule exists before or alongside it. A reader who understands the shape of the design can derive the rules; a list of rules alone has to be memorised.

Properties of the design — invariants, limits, contracts — are result knowledge and belong in the description. Work instructions, test choreography and when-this-is-done checklists are process; keep them out of result documents.

Most of a result document is narrative or descriptive. A procedure or example that is genuinely part of the thing — how a call is made, a key-to-value mapping — may read procedurally, but that is the exception, not the default voice.

## Process records

Process records are a normal, valued genre and live as their own notes in the knowledge base. They are where uncertainty, alternatives, evidence and disagreement are allowed to exist. Typical kinds:

- decision records: context, options, the choice, consequences
- investigations and spikes: question, method, evidence, conclusion
- change notes: what changed, why, when
- proposals, meeting notes, open questions

Write them chronologically and with dates. They may refer to people and to rejected options; that is their job. They may link to result documents, but result documents do not narrate them. Once a process record's outcome is settled, update the result document to the new truth and let the record stand as history.

## Editing workflow

When something changes or a new fact is learned:

1. Decide which genre it is. How it is now is result knowledge; how we got here, what was chosen and why is process.
2. Rewrite the relevant result document in place so it reads as if it had always described the current design. Do not leave old statements beside new ones, and do not append a note explaining the edit.
3. If the reasoning or history matters to future readers, create a separate process-record note (or add a dated entry to one), and link to it from the result document only as a reference, not as narrative.
4. Let version-control history carry what changed and when.

When reviewing a result document, look for change history, editorial meta-commentary and imperative checklist tone; rewrite or move them out rather than polishing them in place.

## Before and after

Before — a result document carrying process and speaking as an instruction list:

> Version: v0.3 draft · 2026-12-26
>
> v0.3 change: the token model now stores handles instead of values.
>
> - Pages must not use raw colors.
> - A missing token MUST fail during preheat.
> - TODO: decide the base framework later.

After — the same knowledge as a description of the design:

> A token is a typed handle. A page holds the handle and asks a prepared theme snapshot for its value; the value itself lives in the snapshot, not in the variable.
>
> A page cannot supply raw styles. It chooses a semantic component or a token handle, so a color or a spacing value has exactly one home in the theme files. A theme becomes usable only after every value it needs has been resolved and converted. A missing or mistyped value therefore fails before the theme is activated, never as a partial theme on screen.
>
> Which rendering base carries this system has not been settled; see the selection record.

The after version carries no dates, versions, decisions or tasks; those remain in the process record and in git.

## Quick self-check

- Would this paragraph still be true if I deleted every sentence about the document or the process? If not, those sentences do not belong.
- Is the subject of each sentence the design, or the writing of it?
- Does any heading or line carry a version, date, status, author or what-changed note?
- Could this be a paragraph instead of a bullet list? If it reads like a task list or a rulebook, rewrite it as a description.
- If a reader asked how X works now, would they get a direct answer here, or would they first have to sift through history?
