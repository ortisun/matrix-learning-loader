use super::{Locale, Recall, textarea_text};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct VisualRecall {
    pub width: i32,
    pub height: i32,
    pub description: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct VisualCardDraft {
    pub question: String,
    pub answer: String,
    pub description: String,
    pub target: String,
    pub x: String,
    pub y: String,
    pub mask_width: String,
    pub mask_height: String,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum VisualCardNotice {
    Invalid,
    InvalidImage,
    InvalidMask,
    Quota,
    Conflict,
}

fn server_notice(locale: Locale, value: Option<VisualCardNotice>) -> Option<AnyView> {
    value.map(|notice| {
        let message = match notice {
            VisualCardNotice::Invalid => locale.text(
                "Review the submitted values and try again.",
                "Revise os valores enviados e tente novamente.",
            ),
            VisualCardNotice::InvalidImage => locale.text(
                "Choose a valid PNG within the stated limits.",
                "Escolha um PNG válido dentro dos limites informados.",
            ),
            VisualCardNotice::InvalidMask => locale.text(
                "The mask must be a positive rectangle entirely inside the source image.",
                "A máscara deve ser um retângulo positivo totalmente dentro da imagem original.",
            ),
            VisualCardNotice::Quota => locale.text(
                "The visual-card storage quota has been reached.",
                "A cota de armazenamento de cartões visuais foi atingida.",
            ),
            VisualCardNotice::Conflict => locale.text(
                "This card changed in another session. Review the values and submit again.",
                "Este cartão mudou em outra sessão. Revise os valores e envie novamente.",
            ),
        };
        view! {
            <div class="visual-card-notice" role="alert">
                <strong>{message}</strong>
                <span>{locale.text(
                    "For your privacy, the browser cleared the file field. Select the PNG again before submitting.",
                    "Para sua privacidade, o navegador limpou o campo de arquivo. Selecione o PNG novamente antes de enviar.",
                )}</span>
            </div>
        }
        .into_any()
    })
}

#[component]
fn ImageAndMaskFields(
    locale: Locale,
    description: String,
    initial_x: String,
    initial_y: String,
    initial_width: String,
    initial_height: String,
) -> AnyView {
    let coordinate_fields = view! {
        <fieldset class="visual-mask-fields">
            <legend>{locale.text("Occlusion rectangle", "Retângulo de oclusão")}</legend>
            <p id="coordinate-help">{locale.text(
                "Use source-image pixels. The origin (0, 0) is the top-left corner; X moves right and Y moves down. Width and height must be positive.",
                "Use pixels da imagem original. A origem (0, 0) fica no canto superior esquerdo; X cresce para a direita e Y cresce para baixo. Largura e altura devem ser positivas.",
            )}</p>
            <div class="visual-coordinate-grid" aria-describedby="coordinate-help">
                <div class="visual-field compact">
                    <label for="x">{locale.text("Left edge — X (px)", "Borda esquerda — X (px)")}</label>
                    <input type="number" id="x" name="x" min="0" step="1" inputmode="numeric"
                        value=initial_x required/>
                </div>
                <div class="visual-field compact">
                    <label for="y">{locale.text("Top edge — Y (px)", "Borda superior — Y (px)")}</label>
                    <input type="number" id="y" name="y" min="0" step="1" inputmode="numeric"
                        value=initial_y required/>
                </div>
                <div class="visual-field compact">
                    <label for="mask_width">{locale.text("Mask width (px)", "Largura da máscara (px)")}</label>
                    <input type="number" id="mask_width" name="mask_width" min="1" step="1" inputmode="numeric"
                        value=initial_width required/>
                </div>
                <div class="visual-field compact">
                    <label for="mask_height">{locale.text("Mask height (px)", "Altura da máscara (px)")}</label>
                    <input type="number" id="mask_height" name="mask_height" min="1" step="1" inputmode="numeric"
                        value=initial_height required/>
                </div>
            </div>
        </fieldset>
    }
    .into_any();

    let preview = view! {
        <div id="visual-local-preview" class="visual-local-preview" aria-live="polite">
            <div class="visual-preview-label">
                <strong>{locale.text("Local mask preview", "Prévia local da máscara")}</strong>
                <span id="visual-preview-dimensions"></span>
            </div>
            <p id="visual-preview-error" class="visual-preview-error" role="alert" hidden></p>
            <figure id="visual-preview-stage" class="visual-preview-stage" hidden>
                <img id="visual-preview-image" alt=locale.text(
                    "Local preview of the selected source image",
                    "Prévia local da imagem original selecionada",
                )/>
                <svg id="visual-preview-overlay" class="visual-mask-overlay" aria-hidden="true"
                    viewBox="0 0 1 1" preserveAspectRatio="xMidYMid meet">
                    <rect id="visual-preview-rectangle" x="0" y="0" width="0" height="0"/>
                </svg>
            </figure>
            <div id="visual-preview-placeholder" class="visual-preview-empty">
                <p>{locale.text(
                    "Select a PNG to check the rectangle before submitting.",
                    "Selecione um PNG para conferir o retângulo antes de enviar.",
                )}</p>
            </div>
            <p class="visual-preview-privacy">{locale.text(
                "Previewed locally with a temporary browser URL; no upload happens until Submit.",
                "Prévia local com uma URL temporária do navegador; nenhum envio ocorre antes de Enviar.",
            )}</p>
        </div>
    }
    .into_any();

    view! {
        <section class="visual-card-section visual-card-image" aria-labelledby="visual-image-heading">
            <div class="visual-card-section-heading">
                <div>
                    <h2 id="visual-image-heading">{locale.text("Image and mask", "Imagem e máscara")}</h2>
                    <p>{locale.text(
                        "Choose a source image, describe it, and position one rectangular mask.",
                        "Escolha uma imagem original, descreva-a e posicione uma máscara retangular.",
                    )}</p>
                </div>
            </div>
            <div class="visual-image-workspace">
                <div class="visual-image-controls">
                    <div class="visual-file-field">
                        <label for="image">{locale.text("PNG image", "Imagem PNG")}</label>
                        <input type="file" id="image" name="image" accept="image/png,.png" required/>
                        <small>{locale.text(
                            "One PNG · up to 1 MiB · at most 1600 px per side · at most 1,000,000 pixels total.",
                            "Um PNG · até 1 MiB · no máximo 1600 px por lado · no máximo 1.000.000 de pixels no total.",
                        )}</small>
                        <p class="visual-file-help">{locale.text(
                            "Choose another file to replace the selection. Use the browser's clear action, when available, to remove it.",
                            "Escolha outro arquivo para substituir a seleção. Use a ação de limpar do navegador, quando disponível, para removê-la.",
                        )}</p>
                    </div>
                    <div class="visual-field">
                        <label for="description">{locale.text("Accessible image description", "Descrição acessível da imagem")}</label>
                        <textarea id="description" name="description" required maxlength=320>{textarea_text(&description)}</textarea>
                        <small>{locale.text(
                            "Describe the visible context without naming the hidden answer, in 320 characters or fewer.",
                            "Descreva o contexto visível sem citar a resposta oculta, em até 320 caracteres.",
                        )}</small>
                    </div>
                    {coordinate_fields}
                </div>
                {preview}
            </div>
        </section>
    }
    .into_any()
}

#[component]
pub fn CreateVisualCardScreen(
    locale: Locale,
    edition: String,
    title: String,
    id: String,
    csrf: String,
    draft: Option<Box<VisualCardDraft>>,
    notice: Option<VisualCardNotice>,
) -> AnyView {
    let draft = draft.map_or_else(VisualCardDraft::default, |draft| *draft);
    let target = if draft.target.is_empty() {
        "90".to_owned()
    } else {
        draft.target
    };
    let x = if draft.x.is_empty() {
        "0".to_owned()
    } else {
        draft.x
    };
    let y = if draft.y.is_empty() {
        "0".to_owned()
    } else {
        draft.y
    };
    let mask_width = if draft.mask_width.is_empty() {
        "1".to_owned()
    } else {
        draft.mask_width
    };
    let mask_height = if draft.mask_height.is_empty() {
        "1".to_owned()
    } else {
        draft.mask_height
    };

    view! {
        <article class="visual-authoring-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/lessons/{edition}", locale.code())>{title}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Visual flashcard", "Cartão visual")}</span>
            </nav>
            <header class="visual-authoring-heading">
                <p class="visual-authoring-eyebrow">{locale.text("Image occlusion", "Oclusão de imagem")}</p>
                <h1>{locale.text("Create a visual flashcard", "Criar cartão visual")}</h1>
                <p>{locale.text(
                    "Hide one meaningful region of an image, then recall what belongs there.",
                    "Oculte uma região relevante da imagem e depois recorde o que pertence àquele espaço.",
                )}</p>
            </header>
            {server_notice(locale, notice)}
            <form class="visual-card-form" method="post" enctype="multipart/form-data">
                <input type="hidden" name="id" value=id/>
                <input type="hidden" name="csrf" value=csrf/>
                <section class="visual-card-section visual-card-copy" aria-labelledby="visual-copy-heading">
                    <div class="visual-card-section-heading">
                        <div>
                            <h2 id="visual-copy-heading">{locale.text("Recall prompt", "Enunciado de recordação")}</h2>
                            <p>{locale.text(
                                "Write the cue and the answer you expect to recall.",
                                "Escreva a pista e a resposta que você espera recordar.",
                            )}</p>
                        </div>
                    </div>
                    <div class="visual-copy-grid">
                        <div class="visual-field">
                            <label for="question">{locale.text("Question", "Pergunta")}</label>
                            <textarea id="question" name="question" required maxlength=8000>{textarea_text(&draft.question)}</textarea>
                        </div>
                        <div class="visual-field">
                            <label for="answer">{locale.text("Answer", "Resposta")}</label>
                            <textarea id="answer" name="answer" required maxlength=32000>{textarea_text(&draft.answer)}</textarea>
                        </div>
                        <div class="visual-field compact">
                            <label for="target">{locale.text("Desired retention (%)", "Retenção desejada (%)")}</label>
                            <input type="number" id="target" name="target" min="70" max="99" step="1"
                                inputmode="numeric" value=target required/>
                            <small>{locale.text("Whole number from 70 to 99.", "Número inteiro de 70 a 99.")}</small>
                        </div>
                    </div>
                </section>
                <ImageAndMaskFields locale description=draft.description initial_x=x initial_y=y
                    initial_width=mask_width initial_height=mask_height/>
                <div class="visual-card-actions">
                    <button type="submit">{locale.text("Create visual flashcard", "Criar cartão visual")}</button>
                    <p>{locale.text(
                        "During review, the original image appears only after you reveal the answer.",
                        "Durante a revisão, a imagem original só aparece depois que você revela a resposta.",
                    )}</p>
                </div>
            </form>
        </article>
    }
    .into_any()
}

pub(crate) fn review_card(
    locale: Locale,
    card: Recall,
    reveal: bool,
    reveal_href: String,
    action: String,
    class: &'static str,
) -> AnyView {
    let visual = card.visual.as_ref().expect("visual card metadata").clone();
    let width = visual.width.max(1);
    let height = visual.height.max(1);
    let prompt_alt = format!(
        "{} {}",
        locale.text(
            "Image with the answer region hidden.",
            "Imagem com a região da resposta oculta.",
        ),
        visual.description
    );

    view! {
        <section class=class aria-labelledby="visual-review-question">
            <p class="visual-review-eyebrow">{locale.text("Visual recall", "Recordação visual")}</p>
            <h2 id="visual-review-question">{card.question}</h2>
            {card.mistake_entry.map(|id| view! {
                <a class="mistake-origin-link" href=format!("/{}/mistakes/{id}", locale.code())>
                    {locale.text("View original mistake", "Ver erro de origem")}
                </a>
            })}
            {if reveal {
                let answer_alt = format!("{} {}", locale.text(
                    "Complete answer image.",
                    "Imagem completa da resposta.",
                ), visual.description);
                view! {
                    <figure class="visual-review-figure visual-review-answer-image">
                        <img src=format!("/{}/reviews/{}/image/answer", locale.code(), card.id)
                            width=width height=height alt=answer_alt decoding="async"/>
                        <figcaption>{visual.description}</figcaption>
                    </figure>
                    <div class="visual-review-answer">
                        <p>{card.answer}</p>
                        <form method="post" action=action>
                            <input type="hidden" name="sequence" value=card.sequence/>
                            <input type="hidden" name="csrf" value=card.csrf/>
                            <fieldset>
                                <legend>{locale.text("How well did you recall it?", "Como foi sua recordação?")}</legend>
                                <div>{[(1, locale.text("Again", "Errei")), (2, locale.text("Hard", "Difícil")),
                                    (3, locale.text("Good", "Bom")), (4, locale.text("Easy", "Fácil"))]
                                    .into_iter().map(|(rating, label)| view! {
                                        <button type="submit" name="rating" value=rating>{label}</button>
                                    }).collect_view()}</div>
                            </fieldset>
                        </form>
                    </div>
                }.into_any()
            } else {
                view! {
                    <figure class="visual-review-figure">
                        <img src=format!("/{}/reviews/{}/image/prompt", locale.code(), card.id)
                            width=width height=height alt=prompt_alt decoding="async"/>
                        <figcaption>{visual.description}</figcaption>
                    </figure>
                    <a class="visual-reveal-link" href=reveal_href>{locale.text("Reveal answer", "Revelar resposta")}</a>
                }.into_any()
            }}
        </section>
    }.into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn native_authoring_form_contains_every_bounded_field() {
        let html = view! { <CreateVisualCardScreen locale=Locale::English
        edition="edition-uuid".into() title="Networking".into() id="card-uuid".into()
        csrf="csrf-token".into() draft=None notice=Some(VisualCardNotice::InvalidImage)/> }
        .to_html();

        for expected in [
            "enctype=\"multipart/form-data\"",
            "name=\"image\"",
            "accept=\"image/png,.png\"",
            "name=\"x\" min=\"0\"",
            "name=\"mask_width\" min=\"1\"",
            "name=\"description\"",
            "maxlength=\"320\"",
            "Select the PNG again",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }
}
