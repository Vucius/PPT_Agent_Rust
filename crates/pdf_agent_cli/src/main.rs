use clap::Parser;
use pdf_agent_core::config::PipelineConfig;
use pdf_agent_core::context::{PipelineContext, ServiceRegistry};
use pdf_agent_core::pipeline::cancel_token::CancelToken;
use pdf_agent_core::pipeline::converter::PdfConverter;
use pdf_agent_core::providers::traits::{DocumentProvider, LayoutProvider, OcrProvider};
use pdf_agent_pdf::PdfProvider;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(author, version, about = "PPT_Agent_Rust CLI - PDF to Markdown Converter", long_about = None)]
struct Args {
    #[arg(short, long)]
    input: PathBuf,

    #[arg(short, long)]
    output: Option<PathBuf>,

    #[arg(long, default_value = "auto")]
    ocr_mode: String,

    #[arg(long, default_value = "markdown")]
    format: String,

    #[arg(short, long, default_value_t = false)]
    verbose: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    println!("Loading PDF: {:?}", args.input);
    let provider = PdfProvider::open(&args.input)?;

    let config = PipelineConfig {
        ocr_mode: args.ocr_mode.clone(),
        output_format: args.format.clone(),
        ..Default::default()
    };

    let model_manager = std::sync::Arc::new(pdf_agent_inference::ModelManager::from_config(
        config.models.clone(),
    ));

    let ocr_predictor = std::sync::Arc::new(
        pdf_agent_inference::predictors::OcrPredictor::with_manager(model_manager.clone()),
    );
    let layout_predictor = std::sync::Arc::new(
        pdf_agent_inference::predictors::LayoutPredictor::with_manager(model_manager.clone()),
    );

    if args.verbose {
        let p0_size = provider.page_size(0)?;
        let native = provider.extract_native_text(0)?;
        println!("[DEBUG] Page 0 size: {:?}, native lines: {}", p0_size, native.len());

        let img96 = provider.render_page(0, 96)?;
        let non_white_96 = img96
            .bytes
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] < 240 || px[1] < 240 || px[2] < 240)
            .count();
        println!(
            "[DEBUG] 96-DPI render: {}x{}, bytes={}, non-white pixels={}",
            img96.width,
            img96.height,
            img96.bytes.len(),
            non_white_96
        );
        let layout_blocks = layout_predictor.detect_layout(&img96.bytes, img96.width, img96.height)?;
        println!("[DEBUG] Layout blocks ({}):", layout_blocks.len());
        for b in &layout_blocks {
            println!(
                "  - {:?} conf={:.2} bbox=({:.1},{:.1},{:.1},{:.1})",
                b.block_type, b.confidence, b.bbox.x0, b.bbox.y0, b.bbox.x1, b.bbox.y1
            );
        }

        let img192 = provider.render_page(0, 192)?;
        let det_predictor = pdf_agent_inference::DetectionPredictor::with_manager(model_manager.clone());
        let rgb192 = pdf_agent_inference::image_preprocess::decode_page_image(
            &img192.bytes,
            img192.width,
            img192.height,
        )?;
        let det_boxes = det_predictor.detect_rgb(&rgb192, img192.width as f64, img192.height as f64);
        println!("[DEBUG] DBNet det_boxes ({}):", det_boxes.len());
        let dump_dir = std::env::var("PDF_AGENT_DEBUG_DUMP_DIR").ok();
        let rec_predictor = pdf_agent_inference::RecognitionPredictor::with_manager(model_manager.clone());
        for (idx, d) in det_boxes.iter().take(15).enumerate() {
            println!(
                "  - det[{}] conf={:.2} px=({:.1},{:.1},{:.1},{:.1}) size=({:.0}x{:.0})",
                idx,
                d.confidence,
                d.x0,
                d.y0,
                d.x1,
                d.y1,
                d.x1 - d.x0,
                d.y1 - d.y0
            );
            if let Some(ref dir) = dump_dir {
                let bbox = pdf_agent_core::schema::bbox::BBox::new(d.x0, d.y0, d.x1, d.y1);
                if let Some((crop, clamped)) = pdf_agent_inference::image_preprocess::crop_region_rgb(
                    &rgb192,
                    &bbox,
                    img192.width as f64,
                    img192.height as f64,
                    2,
                ) {
                    let _ = crop.save(format!("{}/crop_{}.png", dir, idx));
                    let rec = rec_predictor.recognize_rgb_crop(&crop, &clamped);
                    println!(
                        "      -> crop {}x{} rec conf={:.3} text={:?}",
                        crop.width(),
                        crop.height(),
                        rec.confidence,
                        rec.text
                    );
                }
            }
        }

        let ocr_lines = ocr_predictor.recognize_text(&img192.bytes, img192.width, img192.height)?;
        println!("[DEBUG] OCR lines ({}):", ocr_lines.len());
        for l in &ocr_lines {
            let font = l.spans.first().map(|s| s.font_name.as_str()).unwrap_or("");
            println!(
                "  - [{}] bbox=({:.1},{:.1},{:.1},{:.1}) text={:?}",
                font, l.bbox.x0, l.bbox.y0, l.bbox.x1, l.bbox.y1, l.text()
            );
        }
    }

    let mut registry = ServiceRegistry::new();
    let ocr_service = std::sync::Arc::new(pdf_agent_core::providers::traits::OcrService::new(
        ocr_predictor,
    ));
    registry.register(ocr_service);

    let layout_service = std::sync::Arc::new(
        pdf_agent_core::providers::traits::LayoutService::new(layout_predictor),
    );
    registry.register(layout_service);

    let ctx = PipelineContext::new(config, registry);

    let cancel_token = CancelToken::new();
    let converter = PdfConverter::new();

    println!("Starting conversion...");
    let (rendered, document) = converter
        .convert("cli_job", &provider, &ctx, &cancel_token, None)
        .await?;

    if args.verbose {
        println!("[DEBUG] Final Document pages: {}", document.pages.len());
        for page in &document.pages {
            println!("  Page {} blocks: {}", page.index, page.blocks.len());
            for b in &page.blocks {
                println!(
                    "    - {} {:?} conf={:.2} review={} text={:?}",
                    b.id, b.block_type, b.confidence, b.needs_review, b.text
                );
            }
        }
    }

    let default_ext = match args.format.as_str() {
        "json" => "json",
        "html" => "html",
        _ => "md",
    };
    let output_path = args
        .output
        .unwrap_or_else(|| args.input.with_extension(default_ext));

    println!("Writing output to: {:?}", output_path);
    std::fs::write(output_path, rendered)?;

    println!("Conversion completed successfully!");
    Ok(())
}
