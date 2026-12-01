fn header_dimensions(header: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

    if header.len() < 33
        || &header[..8] != PNG_SIGNATURE
        || header[8..12] != 13_u32.to_be_bytes()
        || &header[12..16] != b"IHDR"
    {
        return None;
    }

    let width = u32::from_be_bytes(header[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(header[20..24].try_into().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod browser {
    use super::header_dimensions;
    use crate::Locale;
    use js_sys::Uint8Array;
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{Blob, Document, Element, Event, File, HtmlImageElement, HtmlInputElement, Url};

    const MAX_FILE_BYTES: f64 = 1_048_576.0;
    const MAX_SIDE: u32 = 1_600;
    const MAX_PIXELS: u64 = 1_000_000;

    #[derive(Clone)]
    struct PreviewElements {
        dimensions: Element,
        error: Element,
        stage: Element,
        image: HtmlImageElement,
        overlay: Element,
        rectangle: Element,
        placeholder: Element,
        image_input: HtmlInputElement,
        x: HtmlInputElement,
        y: HtmlInputElement,
        mask_width: HtmlInputElement,
        mask_height: HtmlInputElement,
    }

    impl PreviewElements {
        fn from_document(document: &Document) -> Option<Self> {
            Some(Self {
                dimensions: element(document, "visual-preview-dimensions")?,
                error: element(document, "visual-preview-error")?,
                stage: element(document, "visual-preview-stage")?,
                image: element(document, "visual-preview-image")?,
                overlay: element(document, "visual-preview-overlay")?,
                rectangle: element(document, "visual-preview-rectangle")?,
                placeholder: element(document, "visual-preview-placeholder")?,
                image_input: element(document, "image")?,
                x: element(document, "x")?,
                y: element(document, "y")?,
                mask_width: element(document, "mask_width")?,
                mask_height: element(document, "mask_height")?,
            })
        }

        fn reset(&self) {
            self.dimensions.set_text_content(None);
            self.image.remove_attribute("src").ok();
            set_hidden(&self.error, true);
            set_hidden(&self.stage, true);
            set_hidden(&self.placeholder, false);
        }

        fn show_error(&self, message: &str) {
            self.dimensions.set_text_content(None);
            self.error.set_text_content(Some(message));
            set_hidden(&self.error, false);
            set_hidden(&self.stage, true);
            set_hidden(&self.placeholder, false);
        }

        fn show_preview(&self, width: u32, height: u32) {
            self.dimensions
                .set_text_content(Some(&format!("{width} × {height} px")));
            let _ = self
                .overlay
                .set_attribute("viewBox", &format!("0 0 {width} {height}"));
            set_hidden(&self.error, true);
            set_hidden(&self.stage, false);
            set_hidden(&self.placeholder, true);
        }

        fn update_rectangle(&self, dimensions: Option<(u32, u32)>) {
            let values = (
                parse_nonnegative(&self.x),
                parse_nonnegative(&self.y),
                parse_positive(&self.mask_width),
                parse_positive(&self.mask_height),
            );
            let (Some(x), Some(y), Some(width), Some(height)) = values else {
                let _ = self.rectangle.set_attribute("visibility", "hidden");
                return;
            };
            if let Some((image_width, image_height)) = dimensions
                && (x.checked_add(width).is_none_or(|right| right > image_width)
                    || y.checked_add(height)
                        .is_none_or(|bottom| bottom > image_height))
            {
                let _ = self.rectangle.set_attribute("visibility", "hidden");
                return;
            }

            let _ = self.rectangle.remove_attribute("visibility");
            for (attribute, value) in [("x", x), ("y", y), ("width", width), ("height", height)] {
                let _ = self.rectangle.set_attribute(attribute, &value.to_string());
            }
        }
    }

    #[derive(Default)]
    struct PreviewState {
        generation: Cell<u64>,
        url: RefCell<Option<String>>,
        dimensions: Cell<Option<(u32, u32)>>,
    }

    impl PreviewState {
        fn begin_selection(&self) -> u64 {
            let generation = self.generation.get().wrapping_add(1);
            self.generation.set(generation);
            self.dimensions.set(None);
            self.revoke_url();
            generation
        }

        fn is_current(&self, generation: u64) -> bool {
            self.generation.get() == generation
        }

        fn revoke_url(&self) {
            if let Some(url) = self.url.borrow_mut().take() {
                let _ = Url::revoke_object_url(&url);
            }
        }
    }

    fn element<T: JsCast>(document: &Document, id: &str) -> Option<T> {
        document.get_element_by_id(id)?.dyn_into().ok()
    }

    fn set_hidden(element: &Element, hidden: bool) {
        if hidden {
            let _ = element.set_attribute("hidden", "");
        } else {
            let _ = element.remove_attribute("hidden");
        }
    }

    fn parse_nonnegative(input: &HtmlInputElement) -> Option<u32> {
        input.value().parse().ok()
    }

    fn parse_positive(input: &HtmlInputElement) -> Option<u32> {
        input.value().parse().ok().filter(|value| *value > 0)
    }

    fn dimensions_within_limits((width, height): (u32, u32)) -> bool {
        width <= MAX_SIDE
            && height <= MAX_SIDE
            && u64::from(width) * u64::from(height) <= MAX_PIXELS
    }

    async fn read_header(file: &File) -> Result<Vec<u8>, JsValue> {
        let blob: &Blob = file.unchecked_ref();
        let header = blob.slice_with_f64_and_f64(0.0, 33.0)?;
        let buffer = JsFuture::from(header.array_buffer()).await?;
        Ok(Uint8Array::new(&buffer).to_vec())
    }

    fn decode_error(locale: Locale) -> &'static str {
        locale.text(
            "The selected PNG could not be decoded. Choose another image.",
            "Não foi possível decodificar o PNG selecionado. Escolha outra imagem.",
        )
    }

    fn fail(state: &PreviewState, elements: &PreviewElements, message: &str) {
        state.revoke_url();
        state.dimensions.set(None);
        elements.image.remove_attribute("src").ok();
        elements.show_error(message);
    }

    async fn install_picture(
        file: File,
        generation: u64,
        state: Rc<PreviewState>,
        elements: PreviewElements,
        locale: Locale,
    ) {
        let header = read_header(&file).await;
        if !state.is_current(generation) {
            return;
        }
        let Some(dimensions) = header.ok().and_then(|header| header_dimensions(&header)) else {
            fail(&state, &elements, decode_error(locale));
            return;
        };
        if !dimensions_within_limits(dimensions) {
            fail(
                &state,
                &elements,
                locale.text(
                    "Preview unavailable: the image dimensions exceed the stated limits.",
                    "Prévia indisponível: as dimensões da imagem excedem os limites informados.",
                ),
            );
            return;
        }

        let blob: &Blob = file.unchecked_ref();
        let Ok(url) = Url::create_object_url_with_blob(blob) else {
            fail(
                &state,
                &elements,
                locale.text(
                    "The browser could not open a local preview. You can still submit the form.",
                    "O navegador não conseguiu abrir a prévia local. Você ainda pode enviar o formulário.",
                ),
            );
            return;
        };
        state.url.replace(Some(url.clone()));
        elements.image.set_src(&url);

        let decoded = JsFuture::from(elements.image.decode()).await.is_ok();
        if !state.is_current(generation) {
            return;
        }
        if !decoded
            || elements.image.natural_width() != dimensions.0
            || elements.image.natural_height() != dimensions.1
        {
            fail(&state, &elements, decode_error(locale));
            return;
        }

        state.dimensions.set(Some(dimensions));
        elements.update_rectangle(Some(dimensions));
        elements.show_preview(dimensions.0, dimensions.1);
    }

    fn attach_coordinate_listener(elements: &PreviewElements, state: Rc<PreviewState>) {
        let listener_elements = elements.clone();
        let listener = Closure::<dyn FnMut(Event)>::new(move |_| {
            listener_elements.update_rectangle(state.dimensions.get());
        });
        for input in [
            &elements.x,
            &elements.y,
            &elements.mask_width,
            &elements.mask_height,
        ] {
            let _ =
                input.add_event_listener_with_callback("input", listener.as_ref().unchecked_ref());
        }
        listener.forget();
    }

    fn attach_image_listener(elements: &PreviewElements, state: Rc<PreviewState>, locale: Locale) {
        let listener_elements = elements.clone();
        let listener_state = Rc::clone(&state);
        let listener = Closure::<dyn FnMut(Event)>::new(move |_| {
            let generation = listener_state.begin_selection();
            listener_elements.reset();
            listener_elements.update_rectangle(None);

            let Some(file) = listener_elements
                .image_input
                .files()
                .and_then(|files| files.item(0))
            else {
                return;
            };
            let blob: &Blob = file.unchecked_ref();
            if blob.type_() != "image/png" {
                listener_elements.show_error(locale.text(
                    "Preview unavailable: choose a PNG file.",
                    "Prévia indisponível: escolha um arquivo PNG.",
                ));
                return;
            }
            if blob.size() > MAX_FILE_BYTES {
                listener_elements.show_error(locale.text(
                    "Preview unavailable: the PNG is larger than 1 MiB.",
                    "Prévia indisponível: o PNG tem mais de 1 MiB.",
                ));
                return;
            }

            let elements = listener_elements.clone();
            let state = Rc::clone(&listener_state);
            spawn_local(install_picture(file, generation, state, elements, locale));
        });
        let _ = elements
            .image_input
            .add_event_listener_with_callback("change", listener.as_ref().unchecked_ref());
        listener.forget();
    }

    pub(super) fn mount(document: &Document, locale: Locale) -> bool {
        let Some(root) = document.get_element_by_id("visual-local-preview") else {
            return false;
        };
        if root.get_attribute("data-preview-mounted").as_deref() == Some("true") {
            return true;
        }
        let Some(elements) = PreviewElements::from_document(document) else {
            return true;
        };

        let _ = root.set_attribute("data-preview-mounted", "true");
        let state = Rc::new(PreviewState::default());
        elements.reset();
        elements.update_rectangle(None);
        attach_coordinate_listener(&elements, Rc::clone(&state));
        attach_image_listener(&elements, state, locale);
        true
    }
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
pub(super) fn mount(document: &web_sys::Document, locale: crate::Locale) -> bool {
    browser::mount(document, locale)
}

#[cfg(test)]
mod tests {
    use super::header_dimensions;

    fn png_header(width: u32, height: u32) -> [u8; 33] {
        let mut header = [0_u8; 33];
        header[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        header[8..12].copy_from_slice(&13_u32.to_be_bytes());
        header[12..16].copy_from_slice(b"IHDR");
        header[16..20].copy_from_slice(&width.to_be_bytes());
        header[20..24].copy_from_slice(&height.to_be_bytes());
        header
    }

    #[test]
    fn reads_dimensions_from_the_fixed_png_header() {
        assert_eq!(
            header_dimensions(&png_header(1_600, 625)),
            Some((1_600, 625))
        );
    }

    #[test]
    fn rejects_truncated_or_malformed_ihdr_headers() {
        let mut wrong_chunk = png_header(20, 10);
        wrong_chunk[12..16].copy_from_slice(b"IDAT");
        let mut wrong_length = png_header(20, 10);
        wrong_length[8..12].copy_from_slice(&12_u32.to_be_bytes());
        let mut wrong_signature = png_header(20, 10);
        wrong_signature[0] = 0;

        assert_eq!(header_dimensions(&wrong_chunk[..32]), None);
        assert_eq!(header_dimensions(&wrong_chunk), None);
        assert_eq!(header_dimensions(&wrong_length), None);
        assert_eq!(header_dimensions(&wrong_signature), None);
    }

    #[test]
    fn rejects_zero_dimensions() {
        assert_eq!(header_dimensions(&png_header(0, 10)), None);
        assert_eq!(header_dimensions(&png_header(10, 0)), None);
    }
}
