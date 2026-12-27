# Known issues

## V8: what is open

- **Real Google was never used**, only a pretend one on this PC: spoken corrections, holding his voice back on action turns, the shared view, harder thinking for harder requests. Whether the shared view's message is accepted by the real service is read from Google's documentation, which names the field but shows no raw example.
- **CapCut was never opened.** Values painted by a program itself are read by Windows' text recognition and changed by double-clicking the number, typing and Enter. In CapCut that may need another gesture.
- **Windows shows a new value, but did the program take it?** Fields and old sliders are changed the way a person would, and the test editor's own log agrees. Another program could still ignore it, and JARVIS would not know.
- Qt, WPF and similar programs get their text typed instead, because they may ignore a value given directly. That needs the window in front. Tried with none of them.
- **Cutting him off by talking** happens in the window by loudness, before Google notices. The threshold was set at a desk without a person: he may stop when something else is loud, or not at a quiet word.
- When he must not say what he was about to say, Windows' own voice says the truth instead. The change of voice is noticeable.
- Claims are recognised in English wordings that are listed in `truth.rs`. An unusual one can slip through in writing; aloud too.
- Settings saved by V8 contain `screen_live` and `pointer_speed`. V7 doesn't know them, sets the file aside and starts in observer mode. Keep a copy of `config.json` before going back.
- "From the original" is known until JARVIS is closed, or 20 minutes pass without a change.

## Not tried for real

Tests never use the owner's Google key, so these work only against a pretend Google so far: live voice in V7, drawings, long jobs, finding buttons without names, and answers from documents.

- **Hand control** has been tried with a photo of real hands through a pretend camera. Nobody has pinched, thrown or played anything yet, and no real clap has been heard.
- **CapCut, Canva, Google Docs, YouTube Studio and web code editors** were never tried. The mouse was tested in a window that draws everything itself, like CapCut.
- **Ticking a box in another program** failed once in about ten runs, with an unknown cause.
- **"Allowed" said aloud** was tried only with a pretend Google.
- The first-time microphone question is tested up to JARVIS standing still and clickable. The click on "Allow" itself was not.

## Limits

- The hand window takes about 650 MB and 7% of the processor. About 85 MB stay in use after it closes, until JARVIS is restarted.
- The very first start of hand control on a computer can take over ten seconds, later ones about six.
- Each floating panel that was opened and closed leaves a little under 1 MB.
- Next to the mouse there are no buttons for a recording, because clicks go through him. Say or type "stop recording".
- **Without Google, questions about the present can get an old answer.** "Who is the prime minister of Japan right now?" was answered with somebody from the 1940s, because the offline way reads the first Wikipedia page that fits. The source is shown.
- In VS Code, JARVIS didn't find "Open Folder", though it pressed "File". Seen in V6, not looked into.

## Left out on purpose

- Skills that run commands. JARVIS never runs a shell command.
- Posting, sending, buying and deleting without a yes, also where a video shows it.
- Calendar, Gmail and other accounts. They need a sign-in that isn't built.
