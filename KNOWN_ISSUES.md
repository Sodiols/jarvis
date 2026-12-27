# Known issues

## Not tried for real

Tests never use the owner's Google key, so these work only against a pretend Google so far: live voice in V7, drawings, long jobs, finding buttons without names, and answers from documents.

- **Hand control** has been tried with a photo of real hands through a pretend camera. Nobody has pinched, thrown or played anything yet, and no real clap has been heard.
- **CapCut, Canva, Google Docs, YouTube Studio and web code editors** were never tried. The mouse was tested in a window that draws everything itself, like CapCut.
- **Ticking a box in another program** failed once in about ten runs, with an unknown cause.
- **Pressing the shortcuts** by keyboard was last tested in V6. V7 checks only that Windows knows them.
- The first-time microphone question is tested up to JARVIS standing still and clickable. The click on "Allow" itself was not.

## Limits

- The hand window takes about 650 MB and 7% of the processor. About 85 MB stay in use after it closes, until JARVIS is restarted.
- The very first start of hand control on a computer can take over ten seconds, later ones about six.
- Each floating panel that was opened and closed leaves a little under 1 MB.
- Next to the mouse there are no buttons for a recording, because clicks go through him. Say or type "stop recording".
- Google sometimes says it did something without asking for the action. The offline AI has a check for this, the live voice doesn't.
- **Without Google, questions about the present can get an old answer.** "Who is the prime minister of Japan right now?" was answered with somebody from the 1940s, because the offline way reads the first Wikipedia page that fits. The source is shown.
- In VS Code, JARVIS didn't find "Open Folder", though it pressed "File". Seen in V6, not looked into.

## Left out on purpose

- Skills that run commands. JARVIS never runs a shell command.
- Posting, sending, buying and deleting without a yes, also where a video shows it.
- Calendar, Gmail and other accounts. They need a sign-in that isn't built.
