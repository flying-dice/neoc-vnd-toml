# Can a new reader use the module from its documentation?

Assign one fresh reader one task and one documentation set. The reader sees only the zipped packet in a clean workspace. A facilitator grades the first submission later against the exact release named in that packet. Humans and fresh-context agents can take the same tasks. For agents disable browsing, shell access and repository tools during the attempt.

| Task | Observable behavior | Held-out checks |
|---|---|---:|
| Read | Extract settings and locate malformed text with `decode_string` | 2 |
| Publish | Choose compact or pretty output and handle an unsupported value | 3 |
| Transfer | Consume a host reader, write a document, and preserve I/O and decoding errors | 4 |

Use the repository README alone, the release declarations alone, and the two together. Here “README” means the native module README. The archive currently ships the declarations. The declarations and combined packets include the public functions’ tested Luau docstring examples, copied from the selected archive. Hold back the independent grading cases so the score measures transfer to a new task. Comparing these three conditions helps locate missing guidance. Keep the task wording, module release, participant experience, and agent model/settings comparable. Assign conditions randomly within each task; avoid giving a reader the same task twice. For a first pilot use three independent attempts per cell (27 attempts). Report counts alongside percentages.

## Run an attempt

From the native module directory with a built tiny host and a matching local release archive:

```sh
archive=native-archive.tar.gz   # set this to the archive produced by package.py
python3 eval/run.py prepare --archive "$archive" --task transfer --docs combined --packet attempt.zip
```

Give the reader only `attempt.zip`. Collect their frozen `answer.luau` and `notes.md` before showing any test output. Keep held-out cases, prior submissions and this facilitator guide out of the reader’s context. Grade on the platform and architecture of the selected archive.

```sh
python3 eval/run.py grade --archive "$archive" --packet attempt.zip --participant reader-01 \
    --answer answer.luau --notes notes.md > result.json
```

Omit `--answer` to record an abstention. A failing or incomplete attempt returns exit code 1 and still writes its result. Keep the packet, submission and result together. Build or platform errors are facilitator errors; correct those and regrade the same frozen answer.

## Interpret the results

Track first-attempt **task passes / assigned readers** for each task and documentation set. A task passes when all its held-out checks pass. Include abstentions in the denominator. Use individual check failures to find where a reader got stuck.

Read the submitted citations against the exact packet. Mark each API decision **supported**, **guessed**, or **missing from the packet**. A claim is supported when the cited material supplies the needed fact. Record the manual outcome separately from the executable score. A correct guess can pass code checks while revealing a documentation gap.

For each recurring failure, record the task, check, missing fact and attempted citation. Change the public docs or declaration comments, regenerate the types if needed, rebuild the archive, and repeat with fresh readers. Compare before/after counts on the same task and condition. Harness self-checks verify grading mechanics; only independent reader attempts establish comprehension.
