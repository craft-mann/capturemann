# ASK-1 manual script: Ask AI, one recording (Preview)

Needs a person at a computer, a build that includes `llama-server` (`make llama`, then `make bundle-dev` on a Mac), a downloaded text model (AI-7) and room for the search model (about 635 MB). Everything runs on this computer; the checks below include a network look. Record the result in `verification/` (template in its README). Nothing here is "verified" without that report.

## Setup
- Own instance: separate `CAPTUREMANN_SOCKET`, `CAPTUREMANN_LIBRARY`, `CAPTUREMANN_CONFIG_DIR` (never your daily copy).
- Put 6 or more transcribed recordings in the library (record short ones, or import audio and press Transcribe): at least two on different topics, and if you test Vietnamese, one in Vietnamese. Write down one fact from each recording (a number, a name, a decision) before you start; these are your questions.

## 1. Off by default (ASK-1)
1. Fresh library: Settings -> AI models -> "Ask AI" shows the switch off, **Preview**, and the search model not downloaded. The recording editor's Ask AI tab says it is off and offers **Open AI models**. `capturemann ai ask "x"` exits 2 with `ask_library_off`. No `llama-server` process runs.

## 2. Set up (ASK-1)
1. Turn the switch on without a text model: the page says what is missing (text model), nothing hangs. Download a text model (AI-7).
2. Press Download for the search model. Expected: the size and licence first; nothing downloads before you confirm; progress; the download can be cancelled and resumes. `capturemann ai ask-model` agrees.
3. Remove the search model and download again: the removal asks for confirmation.
4. With both models present: the status reads "indexed n of m" and reaches m of m; the Ask AI tab of a transcribed recording offers the question box. While it indexes, asking says it is still indexing and how far.

## 3. Ask across the library with the CLI or MCP (ASK-2; the app shows no library-wide page in 0.4.1)
0. These steps use `capturemann ai ask` or the MCP tool `ask_library` without `--capture`; the app asks about one recording only (section 6).
1. For each fact you wrote down, ask it in your own words. Expected: an answer with numbered sources; each source opens the recording at that moment (the player is at the right second); the quoted words are in the transcript.
2. Ask something no recording mentions. Expected: "Not found in your recordings", with the nearest recordings listed, never a guess.
3. Ask about something that assumes a fact that is not there ("what did X say about Y" when X never spoke). Expected: not found, or an answer that says so; note any answer that names the wrong person.
4. Ask in Vietnamese about the Vietnamese recording (if any). Expected: the answer is in Vietnamese and cites the right moment.
5. Edit a word in a transcript, wait for the status, ask for that word: the new word is found, the old one is not.
6. Delete a recording: its facts are no longer found.
7. The same question through `capturemann ai ask "..." --json` and the MCP tool `ask_library` gives the same answer and sources.

## 4. Privacy and resources (ASK-1, AC6)
1. With a network monitor (Little Snitch, `lsof -i`, Resource Monitor): during indexing and asking, only loopback traffic; none when the switch is off. The only outside traffic is the search-model download you confirmed.
2. Memory: note the peak of the two `llama-server` processes while an answer is written (the M4 Pro measured 5.9 GB). Both processes end about a minute after the last question.
3. Turn the switch off: no process runs, no indexing.

## 5. Screen and words
- The Ask AI tab and the AI-page section: nothing cut off at the default size and at 960 pt; keyboard reachable (the box, send, each source); screen reader names; the pseudo-locale (`CAPTUREMANN_PSEUDO_LOCALE=1`) shows no overlap. The Preview tag is shown. Vietnamese texts are drafts: read them.

## Pass
Every fact found at the right moment, every unknown question "Not found", no wrong source opened, loopback only. Write down wrong answers (question, what it said) as findings, with counts, not recordings' content.

## 6. One recording: the Ask AI tab (ASK-4; the way people use it)

1. Open a transcribed recording (screen and audio, one each). Expected: an **Ask AI** tab, after Report on a screen recording, third in the side panel of an audio recording; the Preview tag is shown.
2. With the switch off or the search model missing: one sentence and **Open AI models**, no input box. With both on: three starter questions and the input box.
3. Click a starter, then type a question about something said in this recording. Expected: an answer with `[n]` sources; each source moves the playhead to that second in this recording; nothing is cited from another recording.
4. Ask something not said in this recording (a fact from another recording). Expected: "Not found in this recording".
5. Open a recording that is not transcribed and ask. Expected: "This recording has no transcript yet. Transcribe it, then ask."
6. Open another recording: the thread is empty. Tab, Enter and Escape reach the box, the starters and each source; the pseudo-locale shows no cut text at the default size and at 960 pt.

## 7. Saved chats and question templates (0.4.2)

1. In a transcribed recording, ask two questions in the Ask AI tab. Close the recording and open it again. Expected: **History** lists the chat; opening it shows both questions with their answers and sources, and a source still moves the playhead.
2. Click **New chat**: the thread is empty and the old chat stays in History. Ask one question; History now lists two chats, the newest first.
3. Delete a chat with its bin icon: it leaves the list; the other chat is unchanged.
4. Open another recording: its History is empty, not the first recording's chats.
5. Quit and start the app: the chats are still there. Delete the recording: its chats are gone (the folder `ask-chats/` in the config folder has no file for it).
6. The file `ask-chats/<id>.json` is readable by you only (mode 600); it holds questions and answers, which is private data: never attach it to a report.
7. Click **More questions**: six general templates (Meeting summary, Decisions, Action items, Open questions, Risks and blockers, Numbers and dates). Each fills the box with its question and asks it. **Fewer questions** folds them.
8. Edit a word in the transcript and ask for it at once (within a few seconds): the answer waits for the index and finds the new word.
9. The Vietnamese texts of these controls were read by a native reader on Dec 31, 2026 (`locales/vi-review-0.4.2-ask-reviewed.md`): check them on screen.

