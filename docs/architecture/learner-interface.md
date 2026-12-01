# Learner interface

The laboratory layout follows the attempt state. Active attempts put the instructions beside the runtime status, deadline and available action. A completed attempt opens with the total score, completion status and number of fully met criteria. Each artifact row names its outcome and points. Instructions remain available beside the report and follow it on mobile. Language switching preserves the attempt.

Instrument Sans supplies the title, body and numeric score. The Latin variable font is self-hosted from Fontsource 5.3.0 with its SIL Open Font License in `apps/web/assets`. Artifact names use monospace. Icons accompany written outcomes. The light and dark palettes follow the browser preference.

For future screens, apply the frontend-design skill to the visual hierarchy, frontend-ui-engineering to responsive implementation and keyboard interaction, and browser-testing-with-devtools to runtime inspection when available. The repository's Playwright harness runs a real Chromium browser and exercises the Leptos application with PostgreSQL-backed synthetic attempts. Keep first-party interaction logic in Rust.

## Browser acceptance

Run the laboratory path in the [web verification harness](../../infrastructure/labs/README.md). The layout check opens the completed attempt in each interface language, verifies the back link receives visible keyboard focus and checks column placement and horizontal overflow at 320, 768, 1024 and 1440 CSS pixels. Set `LAB_SCREENSHOT_DIR` to an existing directory when running the harness to capture the narrow dark view and wide light view. The synthetic exercise text is authored in English.
