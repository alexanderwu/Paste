# Paste: ideas after 1.0.0

Written 2026-12-27 to react to later. Nothing here is decided. Short answers are fine, and so is "don't care".

## How I use it

1. **What do I paste most, and where?** For example, job application forms, emails, chat replies or code.
   - Answer:
2. **What was the last thing that was annoying or slow in Paste?** If it hasn't had enough use yet, a few days of real use may be the best next step.
   - Answer:
3. **Is Paste usually pinned beside a form, or opened to grab one thing and closed?** Pinned use favours a smaller window. Quick grabs favour a keyboard shortcut.
   - Answer:

## Ideas

4. **Which would I use every day?** Pick up to three.

| Pick | Idea | What it would feel like | Main cost |
|---|---|---|---|
| | **A. Global shortcut** | Press a key anywhere to bring up Paste with search ready | Could clash with other apps' shortcuts |
| | **B. Paste automatically** | Enter puts the snippet straight into the app you were using | Riskiest: it could paste into the wrong place |
| | **C. Compact mode** | A slim window with only search and a few rows | Another layout to maintain |
| | **D. Fill-in blanks** | A snippet with `{company}` asks for the value before copying | Needs its own small form |
| | **E. Copy several in a row** | Step through name, email and phone without searching each time | Needs a clear way to show what's next |
| | **F. Create snippets in the app** | Save what's on the clipboard as a new file | Paste would start writing to the snippet folder |
| | **G. Favourites** | Chosen snippets always stay at the top | Overlaps with usage ranking |
| | **H. Search inside text** | Find a snippet by its contents, not only its title | More, looser matches |

A to D, F and H are listed as deferred in [PLAN.md](PLAN.md) in some form, so picking one means updating the plan.

5. **Is anything about the look bothersome?** For example row height, text size, the preview panel's size or the tag chips. Is a light/dark switch needed, or is following Windows fine?
   - Answer:
6. **Should the pinned window fade by itself?** It could turn see-through when not in use and solid when pointed at, so the slider is needed less often.
   - Answer:

## Claude's suggestion

Start with **A and C**, then **D or E** if Paste is mostly used for forms. A and C cut the effort of every use. Leave **B** until last, because a wrong paste into a form or chat is hard to undo.

Questions 1 and 3 would change that order the most.

## Still to check by hand from 1.0.0

- [ ] Run the real installer, `src-tauri/target/release/bundle/nsis/Paste_1.0.0_x64-setup.exe`. Only silent installs were tested.
- [ ] Repeat the desktop check in PLAN.md on the installed app.
- [ ] Press Ctrl+E on a text snippet and confirm that Sublime Text opens it.
- [ ] Drag the window by the heading of the Properties dialog.
- [ ] At 150% display scaling, check where the right-click and "⋯" menus open.
