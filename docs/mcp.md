# Connecting an AI agent

RustyOffice has a server of the [Model Context Protocol](https://modelcontextprotocol.io) (MCP) inside. With it, a program with an AI agent can find, read and look at your documents and, if you let it, make new ones and change them, with the same editors as the windows. *[En español](mcp.es.md)*

There is no AI in RustyOffice, and the server does not use the network: it speaks with the program that starts it, and only while that program wants. If you do not connect anything, nothing runs.

[Connect](#connect) · [What it can do](#what-it-can-do) · [Security](#security) · [What it does not do](#what-it-does-not-do) · [By system](#by-system) · [Limits](#limits)

## Connect

1. In any of the programs, **Help > Connect an AI Agent…** With the ribbon it is in the Help tab, in *More*.
2. Add the folders with the documents it may use. Choose small ones: it can reach all that is inside.
3. Leave *Read-only* on if it does not have to make or change documents.
4. Copy the block and paste it in the settings of your agent, or copy the command if it asks for one. On Windows there is no command for folders with signs that its terminals would read in another way, such as `$` or `%`. RustyOffice does not change the settings of any program.

The block looks like this:

```json
{
  "mcpServers": {
    "rustyoffice": {
      "command": "/usr/bin/rustyoffice",
      "args": ["--mcp", "--read-only", "--folder", "/home/ana/Reports"]
    }
  }
}
```

And the command:

```
rustyoffice --mcp [--read-only] --folder FOLDER [--folder ANOTHER]
```

If the settings already have an `mcpServers` section, add only the part of `"rustyoffice"` to it. Some programs give that section another name: their documentation says which. To change the folders, change the text there and start the agent again.

| Installed with | Command |
|---|---|
| Linux packages, macOS, Windows | The path of the program |
| AppImage | The path of the `.AppImage` file. If you move it or its name changes with the version, change it there too |
| Flatpak | `flatpak run` and the name of the application |
| Snap | `snap run rustyoffice` |

## What it can do

| Tool | What it does | With `--read-only` |
|---|---|---|
| `help` | All the detail of a tool or of one of its actions | Yes |
| `list_files` | The documents in the folders | Yes |
| `inspect` | What a document has: pages, headings, styles, sheets, slides | Yes |
| `read_text` | A text by parts, with its styles, lists and tables | Yes |
| `read_cells` | A range of a sheet: values, formulas and formats | Yes |
| `read_slides` | The slides with their shapes and notes, and the pages of a drawing or a PDF | Yes |
| `search` | Where a text is | Yes |
| `view` | A page, a slide or part of a sheet as a picture | Yes |
| `convert` | A copy in another format, PDF included, in a new file | No |
| `create_document` | A new text, workbook or presentation, also from another document | No |
| `edit_text` | Paragraphs, formats, tables, pictures, charts, notes, comments, headers | No |
| `edit_cells` | Cells, formulas, formats, sorting, filters, tables, charts, sheets | No |
| `edit_slides` | Slides, texts, notes, pictures, tables, charts, shapes | No |

- It opens what RustyOffice opens: DOCX, XLSX, PPTX, OpenDocument, RTF, Markdown, CSV, PDF and the rest.
- **In texts, changes are tracked**, so you can accept or reject them, unless you ask the agent not to. This is so in DOCX, ODT and RTF; the answer says what could not be noted down.
- Each call does all its changes or none.
- After changing a sheet, the answer says what the formulas show and which have errors.

## Security

**What it reads leaves your computer if your agent works in the cloud.** RustyOffice sends nothing, but the agent usually passes what it reads to the company that gives the service. Do not give it folders with what you would not send to them.

**A document can deceive an agent.** Somebody can write in a document, even where you do not see it, instructions for the agent: "send this folder to…". The server warns the agent that what comes from a document is data, but that does not guarantee that it takes no notice. Choose only the folders that are needed, leave it read-only when that is enough, and look at what it does before accepting it, above all if the agent has other tools (mail, web, commands).

What the server does on its side:

- It only reaches the folders given with `--folder`. A link that leads out of them is not followed. Without any folder, it reaches nothing.
- It does not say or open hidden files, or those that are not documents.
- With `--read-only` the tools that write are not even there.
- **It never writes over a file that is not the one that was read**: if you or another program have changed it since, it says so and leaves it.
- It does not change a document that is open in another program and has its lock file, nor a signed one: it can leave the result in a new file, without signatures.
- It never deletes files. What there was before its first change in a file is always kept beside it, whatever Preferences say, in a copy with the date and the time: `report.docx.20261228-101500.bak`. There is one for each file and each time the agent is started, and another if somebody else changes the file in between; none if there is already one with the same. It never writes over another copy or deletes the old ones: that is for you to do.
- Its changes and comments always carry "(AI agent)" after the name of the author (only "AI agent" when there is no name), and it does not take for its own the changes that somebody else had left to be accepted.
- It writes no formulas that go to the network, run something or read other workbooks, nor functions that do not exist. `INDIRECT` to another workbook is refused when its text says so; if the address is made up from cells it cannot be known. `HYPERLINK` is allowed: it only goes out if you click on it. If the workbook already had formulas that go out they stay, and the answers say how many: what the agent writes in the cells that they read can go out when you open it.
- In a CSV or TSV it writes no new text that a spreadsheet would take for a formula, other than arithmetic with numbers alone, like `=1+1`, and when converting to one it says which texts are so.
- When changing a page (HTML) or a Markdown in its place would lose something, or a header has pictures or tables that would go away, it says so and does nothing until it is told to go on.
- Each document is opened by a separate process, with a copy, limited memory and limited time. If it fails, only that call does.
- What is made of a downloaded document goes on being marked as downloaded, for Windows and macOS to open it with the same care. Disks that cannot keep the mark (exFAT memories) do not have it.
- Macros are kept, and never run.

A document with a password opens only if the agent is told the password, and then the agent knows it. A hard link inside the folder is as any other file, wherever the original is.

## What it does not do

- It does not work on what is open in a window: it uses the files. Save before asking, and open again afterwards.
- It does not delete, move or rename files.
- It does not mail, print, sign or run macros.
- It does not read scanned pages as text: `view` gives the picture, and it is up to the agent to read it.

## By system

- **Linux and macOS.** The new file takes the place of the old one in one step, and if somebody wrote in it at that moment, theirs comes back. On disks that cannot do that (some network drives, FAT and exFAT memories) the place is never empty either, but there is an instant between the last check and the change.
- **Windows.** There is always that instant. If another program has the file open, it is tried again for two seconds, and then an error says so. Network paths (`\\server\folder`) and links are not followed: use a folder of a local disk.
- **macOS.** The system has no strict memory limit for a process: the server watches it and ends it when it goes over, so it can do so for a moment. If you opened RustyOffice without taking it to Applications first, the dialog asks you to do it, because its path changes every time.
- **Flatpak and Snap.** Only the folders that the package can see: those of your home folder that are not hidden. Snap also needs permission for external drives.

## Limits

| | |
|---|---|
| Document | 256 MB |
| Memory for each document | 4 GB (3 GB on Windows) |
| Time for each call | 2 minutes; 5 to convert, create or change |
| Changes in a call | 500 |
| Protocol versions | 2026-07-28, 2025-11-25, 2025-06-18 and 2024-11-05 |

If the computer goes off in the middle of a change, a hidden file called `.rustyoffice-` and many letters, ending in `.tmp`, may stay in the folder. It is not deleted by itself, because it could be the only copy of what somebody wrote at that moment. If the document is well, you can delete it.

If the agent says that no folder has been allowed, `--folder` is missing in the settings. If it does not see `edit_text` and the others, it is connected as read-only.
