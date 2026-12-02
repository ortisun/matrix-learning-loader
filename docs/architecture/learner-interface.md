# Learner interface

The laboratory layout follows the attempt state. Active attempts put the instructions beside the runtime status, deadline and available action. A completed attempt opens with the total score, completion status and number of fully met criteria. Each artifact row names its outcome and points. Instructions remain available beside the report and follow it on mobile. Language switching preserves the attempt.

The interface follows the design canvas ("Matrix Learning Loader"). Inter sets the interface and lesson text, Sora the headings and large numbers, Source Serif 4 quotations and card faces, and JetBrains Mono code, numbers and artifact names. The Latin variable fonts are self-hosted from Fontsource with their SIL Open Font Licenses in `apps/web/assets`. Colours come from semantic tokens in `apps/web/style.css` (`--bg`, `--surface`, `--card`, `--text`, `--accent`, `--teal`, `--orange` and others): the dark palette is the canvas's and the light palette keeps the same roles and contrast targets; the browser preference chooses. Icons accompany written outcomes.

The application shell has a left navigation in two groups, Study and Assessment, marking the current section with `aria-current`. Lesson pages use a compact icon rail, timed exams and lab attempts a focus layout without navigation, and narrow screens a scrollable strip under the top bar. The navigation follows `<main>` in the document so keyboard users reach the page first.

For future screens, apply the frontend-design skill to the visual hierarchy, frontend-ui-engineering to responsive implementation and keyboard interaction, and browser-testing-with-devtools to runtime inspection when available. The repository's Playwright harness runs a real Chromium browser and exercises the Leptos application with PostgreSQL-backed synthetic attempts. Keep first-party interaction logic in Rust.

## Browser acceptance

Run the laboratory path in the [web verification harness](../../infrastructure/labs/README.md). The layout check opens the completed attempt in each interface language, verifies the back link receives visible keyboard focus and checks column placement and horizontal overflow at 320, 768, 1024 and 1440 CSS pixels. Set `LAB_SCREENSHOT_DIR` to an existing directory when running the harness to capture the narrow dark view and wide light view. The synthetic exercise text is authored in English.
