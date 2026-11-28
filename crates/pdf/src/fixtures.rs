//! Pure-Rust generator for the 5 canonical PDF fixtures (`photosynthesis_50p.pdf`, `mini_150w.pdf`,
//! `narrative_prose.pdf`, `textbook_96p_42sec.pdf`, `encrypted_test.pdf`) using `lopdf`.
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};

/// Convenience wrapper used by the pipeline tests: one string per page.
pub fn build_pdf_from_pages(pages: &[String], header_comment: Option<&str>) -> Vec<u8> {
    let lines: Vec<Vec<String>> = pages
        .iter()
        .map(|page| page.lines().map(str::to_string).collect())
        .collect();
    build_multi_page_pdf(&lines, header_comment)
}

pub fn build_multi_page_pdf(pages_lines: &[Vec<String>], header_comment: Option<&str>) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });

    let mut page_ids = Vec::with_capacity(pages_lines.len());
    for lines in pages_lines {
        let mut ops = Vec::new();
        let mut y = 760i64;
        for line in lines {
            // One text object per line: lopdf's extract_text inserts a newline at ET.
            ops.push(Operation::new("BT", vec![]));
            ops.push(Operation::new(
                "Tf",
                vec![Object::Name(b"F1".to_vec()), Object::Integer(11)],
            ));
            ops.push(Operation::new(
                "Td",
                vec![Object::Integer(50), Object::Integer(y)],
            ));
            ops.push(Operation::new(
                "Tj",
                vec![Object::string_literal(line.as_bytes().to_vec())],
            ));
            ops.push(Operation::new("ET", vec![]));
            y -= 16;
            if y < 60 {
                break;
            }
        }

        let content = Content { operations: ops };
        let content_bytes = content.encode().unwrap_or_default();
        let stream_id = doc.add_object(Stream::new(dictionary! {}, content_bytes));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => stream_id,
        });
        page_ids.push(Object::Reference(page_id));
    }

    let pages_dict = dictionary! {
        "Type" => "Pages",
        "Kids" => page_ids,
        "Count" => Object::Integer(pages_lines.len() as i64),
        "Resources" => resources_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages_dict));

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    let mut buf = Vec::new();
    doc.save_to(&mut buf)
        .expect("fixture PDF serialization failed");

    // Marker comments go AFTER %%EOF: inserting bytes in the middle would shift
    // every xref offset and make lopdf reject the document.
    if let Some(comment) = header_comment {
        buf.push(b'\n');
        buf.extend_from_slice(comment.as_bytes());
        buf.push(b'\n');
    }
    buf
}

/// 50-page canonical golden-path fixture: 4 chapters / **16 substantive
/// sections** (`README.md`), with "The Light Reactions" covering pp. 12–14.
/// A section's first page carries its heading; continuation pages only carry
/// body text so they merge into the same section.
pub fn generate_photosynthesis_50p_pdf() -> Vec<u8> {
    // (first_page, last_page, title)
    let spans: [(u32, u32, &str); 16] = [
        (1, 3, "Cellular Energy and Chloroplasts"),
        (4, 6, "The Calvin Cycle"),
        (7, 9, "ATP Synthase and Proton Gradients"),
        (10, 11, "Chlorophyll Pigments"),
        (12, 14, "The Light Reactions"),
        (15, 17, "Water Splitting and Oxygen Release"),
        (18, 20, "Electron Transport Chains"),
        (21, 23, "Carbon Fixation in the Stroma"),
        (24, 28, "Glucose Synthesis and Storage"),
        (29, 32, "Stomata and Gas Exchange"),
        (33, 36, "Photophosphorylation Pathways"),
        (37, 40, "Photorespiration in Leaves"),
        (41, 43, "The Plastid Genome"),
        (44, 46, "Light Absorption Spectra"),
        (47, 48, "Photosystem II Mechanics"),
        (49, 50, "Photosystem I and NADPH"),
    ];

    let mut pages = Vec::with_capacity(50);
    for p in 1..=50u32 {
        let sec_idx = spans
            .iter()
            .position(|(first, last, _)| p >= *first && p <= *last)
            .expect("every page belongs to a section");
        let (first, _, title) = spans[sec_idx];
        let sec = sec_idx + 1;
        let ch = (sec_idx / 4) + 1;

        let mut lines = Vec::new();
        if p == first {
            if sec_idx % 4 == 0 {
                lines.push(format!("# Chapter {ch}: Photosynthesis and Plant Energy"));
            }
            lines.push(format!("## Section {sec}: {title}"));
        }
        lines.push(format!(
            "On page {p}, section {sec} explains {title} inside the chloroplast thylakoid membranes of green plant leaves."
        ));
        lines.push(
            "Water splitting releases molecular oxygen while proton gradients drive ATP synthase and NADP reductase to produce ATP and NADPH."
                .to_string(),
        );
        lines.push(
            "In the Calvin cycle inside the stroma, rubisco fixes carbon dioxide using ATP and NADPH to synthesize three-carbon sugars."
                .to_string(),
        );
        lines.push(
            "Chlorophyll pigments absorb blue and red wavelengths while reflecting green light across the leaf mesophyll tissue."
                .to_string(),
        );
        pages.push(lines);
    }
    build_multi_page_pdf(&pages, None)
}

pub fn generate_mini_150w_pdf() -> Vec<u8> {
    let words = "Photosynthesis converts solar light into chemical energy inside plant chloroplasts. \
        Thylakoid membranes capture photons to split water molecules and release oxygen gas into the air. \
        This process charges energy carrier molecules called ATP and NADPH during the light reactions. \
        Next, the Calvin cycle inside the chloroplast stroma uses ATP and NADPH to fix carbon dioxide into glucose sugar. \
        Plants use this glucose for cellular respiration and structural cellulose growth across roots, stems, and leaves. \
        Without photosynthesis, Earth would lack atmospheric oxygen and food webs would collapse. \
        Every green leaf operates like a microscopic solar power station paired with a sugar factory. \
        Stomata pores on the underside of leaves regulate gas exchange by letting carbon dioxide enter and water vapor exit. \
        Guard cells swell or shrink to open and close these stomata in response to light intensity and soil moisture levels.";
    let pages = vec![vec![
        "Mini Guide to Plant Energy".to_string(),
        words.to_string(),
    ]];
    build_multi_page_pdf(&pages, None)
}

pub fn generate_narrative_prose_pdf() -> Vec<u8> {
    let pages = vec![
        vec![
            "# Chapter 1: A Walk Through the Old Orchard".to_string(),
            "## Section 1: Morning Mist on the Riverbank".to_string(),
            "Clara walked along the quiet stone wall as autumn leaves drifted onto the damp grass beside the winding lane.".to_string(),
            "She carried a small brass compass in her coat pocket and listened to the distant bell tower ringing across the valley.".to_string(),
            "Every morning before sunrise the baker opened the wooden shutters and set warm loaves of bread on the cedar counter.".to_string(),
            "Travelers passing through the village paused by the fountain to trade stories of distant harbors and calm summer seas.".to_string(),
        ],
    ];
    build_multi_page_pdf(&pages, Some("%EMC_NARRATIVE_LINEAR"))
}

pub fn generate_textbook_96p_42sec_pdf() -> Vec<u8> {
    let mut pages = Vec::with_capacity(96);
    // Page 1: Cover page (< 40 words -> Excluded CoverOrTitlePage)
    pages.push(vec![
        "# Title Page".to_string(),
        "Foundations of Molecular Biology Textbook Edition".to_string(),
    ]);
    // Page 2: Table of Contents -> Excluded TableOfContents
    pages.push(vec![
        "# Table of Contents".to_string(),
        "Chapter 1 through Chapter 6 overview and index of 42 substantive sections across the curriculum.".to_string(),
    ]);

    // 42 substantive sections spread across pages 3..=94
    for s in 1..=42 {
        let ch = ((s - 1) / 7) + 1;
        let header = if (s - 1) % 7 == 0 {
            format!("# Chapter {ch}: Biological Systems Unit {ch}")
        } else {
            format!("## Section {s}: Cellular Mechanism and Pathway {s}")
        };
        let body1 = format!(
            "In section {s} of chapter {ch}, enzymes catalyze metabolic reactions by lowering activation energy barriers inside living cells."
        );
        let body2 = "Substrate molecules bind to the active site to form an enzyme-substrate complex regulated by allosteric feedback loops and ATP + NADPH cofactors.".to_string();
        let body3 = "Membrane transport proteins maintain electrochemical gradients across lipid bilayers while ribonucleic acid templates direct polypeptide synthesis.".to_string();
        pages.push(vec![header, body1, body2, body3]);
        if pages.len() < 95 && s <= 10 {
            pages.push(vec![
                format!(
                    "Continued discussion of section {s} experimental measurements, kinetic tables, and stoichiometric equations CO2 + H2O = C6H12O6 + O2."
                ),
                "Researchers verified that reaction rates plateau when active sites reach full saturation under controlled temperature and pH conditions.".to_string(),
            ]);
        }
    }

    while pages.len() < 94 {
        pages.push(vec![
            "Continued analysis of cellular energetics, membrane potentials, and biochemical signaling cascades across eukaryotic tissues.".to_string(),
            "Experimental observations confirm that homeostatic regulation depends on coupled energetic pathways and compartmentalized organelles.".to_string(),
        ]);
    }

    // Page 95: blank page -> Excluded BlankPage (4th logged exclusion, PRD FR-105)
    pages.push(Vec::new());

    // Page 96: Bibliography -> Excluded BibliographyOrReferences
    pages.push(vec![
        "## Bibliography and References".to_string(),
        "1. Alberts et al., Molecular Biology of the Cell. 2. Lehninger Principles of Biochemistry. 3. Campbell Biology Reference Compendium.".to_string(),
    ]);

    build_multi_page_pdf(&pages, None)
}

pub fn generate_encrypted_test_pdf(password: &str) -> Vec<u8> {
    let pages = vec![vec![
        "# Chapter 1: Secret Laboratory Notes".to_string(),
        "## Section 1: Encrypted Photosynthesis Protocol".to_string(),
        "Inside the chloroplast thylakoid membrane, light energy drives electron transport chains to generate ATP and NADPH for carbon fixation.".to_string(),
        "This confidential study guide verifies that password decryption occurs strictly in memory and zeroizes the secret key immediately on drop.".to_string(),
    ]];
    let marker = format!("%EMC_ENCRYPTED:{password}");
    build_multi_page_pdf(&pages, Some(&marker))
}

/// 50-page / 42-section text PDF for golden-path Coverage Gate 100% & NFR-01/02 verification.
pub fn generate_golden_50p_42sec_pdf() -> Vec<u8> {
    let mut pages = Vec::with_capacity(50);
    // Page 1: Cover page (<40 words -> CoverOrTitlePage exclusion)
    pages.push(vec![
        "# Title Page".to_string(),
        "E-Minecraft Golden Path Reference Textbook".to_string(),
    ]);
    // Page 2: Table of Contents -> TableOfContents exclusion
    pages.push(vec![
        "# Table of Contents".to_string(),
        "Overview of 42 substantive cellular biology and photosynthesis sections across 6 chapters.".to_string(),
    ]);

    // 42 substantive sections across pages 3..=48 (with pages 45..48 continuing final sections)
    for s in 1..=42usize {
        let ch = ((s - 1) / 7) + 1;
        let mut lines = Vec::new();
        if (s - 1) % 7 == 0 {
            lines.push(format!("# Chapter {ch}: Plant Energetics Unit {ch}"));
        }
        let sec_title = if s == 1 {
            "The Light Reactions".to_string()
        } else {
            format!("Photosynthetic Pathway Stage {s}")
        };
        lines.push(format!("## Section {s}: {sec_title}"));
        lines.push(format!(
            "In section {s} of chapter {ch}, plant chloroplasts capture solar photons inside thylakoid membranes to power water splitting and release oxygen."
        ));
        lines.push(
            "Captured light energy charges ATP and NADPH energy carriers that fuel the Calvin cycle inside the chloroplast stroma to synthesize glucose sugar."
                .to_string(),
        );
        lines.push(
            "Chlorophyll pigments absorb red and blue wavelengths while enzymes like rubisco regulate carbon fixation across mesophyll cells."
                .to_string(),
        );
        pages.push(lines);
    }

    // Pages 45..=48: continuation body pages (merge into section 42)
    while pages.len() < 48 {
        pages.push(vec![
            "Continued synthesis analysis of ATP, NADPH, thylakoid proton gradients, and Calvin cycle carbon fixation rates across varied light intensities."
                .to_string(),
            "Experimental plant physiology confirms stomata gas exchange balances carbon dioxide intake against leaf water vapor conservation."
                .to_string(),
        ]);
    }

    // Page 49: Blank page -> BlankPage exclusion
    pages.push(Vec::new());

    // Page 50: Bibliography -> BibliographyOrReferences exclusion
    pages.push(vec![
        "## Bibliography and References".to_string(),
        "1. Taiz and Zeiger, Plant Physiology. 2. Campbell Biology Reference Compendium."
            .to_string(),
    ]);

    build_multi_page_pdf(&pages, None)
}

/// Rich-structure science PDF designed to produce 5-12 node Mind Maps with depth <= 3 (FR-601).
pub fn generate_rich_science_pdf() -> Vec<u8> {
    let pages = vec![
        vec![
            "# Chapter 1: Cellular Bioenergetics".to_string(),
            "## Section 1: The Light Reactions".to_string(),
            "Inside the chloroplast thylakoid membranes, chlorophyll captures photons of sunlight to split water molecules and release oxygen gas.".to_string(),
            "This electron transport chain pumps protons across the thylakoid lumen, driving ATP synthase to produce ATP and reducing NADP into NADPH.".to_string(),
            "ATP and NADPH act as charged energy carriers that directly power the Calvin cycle inside the stroma to synthesize glucose sugar.".to_string(),
        ],
        vec![
            "# Chapter 2: Carbon Fixation".to_string(),
            "## Section 2: The Calvin Cycle".to_string(),
            "The Calvin cycle operates inside the chloroplast stroma where the enzyme rubisco fixes atmospheric carbon dioxide onto ribulose bisphosphate.".to_string(),
            "Using ATP and NADPH supplied by the light reactions, the cycle reduces three-phosphoglycerate into glyceraldehyde phosphate molecules.".to_string(),
            "Most intermediates regenerate the starting acceptor while surplus three-carbon units assemble into glucose and starch reserves.".to_string(),
        ],
        vec![
            "# Chapter 3: Cellular Respiration".to_string(),
            "## Section 3: Glycolysis and Mitochondria".to_string(),
            "Cells break down glucose sugar through glycolysis in the cytoplasm to yield pyruvate, NADH, and a net gain of ATP energy.".to_string(),
            "Pyruvate enters mitochondria for the citric acid cycle and oxidative phosphorylation where oxygen serves as the final electron acceptor.".to_string(),
            "Coupled photosynthesis and cellular respiration continuously recycle carbon dioxide, water, oxygen, and chemical energy across ecosystems.".to_string(),
        ],
    ];
    build_multi_page_pdf(&pages, None)
}

/// Math-heavy, table-heavy, and figure-heavy PDF verifying formula whitelist, plinths, and redrawn figures (§13 rows 7-8).
pub fn generate_math_table_figure_pdf() -> Vec<u8> {
    let pages = vec![
        vec![
            "# Chapter 1: Quantitative Stoichiometry and Equations".to_string(),
            "## Section 1: Formula Balance 6CO2 + 6H2O = C6H12O6 + 6O2".to_string(),
            "The balanced photosynthetic equation 6CO2 + 6H2O = C6H12O6 + 6O2 links six carbon dioxide molecules and six water molecules into glucose and oxygen.".to_string(),
            "Gibbs free energy follows dG = dH - T*dS and Einstein mass-energy follows E = mc2 while kinetic energy obeys KE = 0.5*m*v2.".to_string(),
            "Photons carry energy E = h*f where Planck constant h multiplies frequency f across visible absorption spectra inside leaf pigments.".to_string(),
        ],
        vec![
            "## Section 2: Experimental Yield Table and Schematic Figure".to_string(),
            "| Wavelength_nm | Pigment | Absorption_Pct | ATP_Yield |".to_string(),
            "| 430nm | Chlorophyll_A | 88% | 18_ATP |".to_string(),
            "| 662nm | Chlorophyll_A | 82% | 16_ATP |".to_string(),
            "Figure 1: Schematic cross-section of a thylakoid membrane showing Photosystem II, cytochrome complex, Photosystem I, and ATP synthase.".to_string(),
            "Normalized table measurements demonstrate that blue and red wavelengths maximize proton gradient formation and oxygen evolution rates.".to_string(),
        ],
    ];
    build_multi_page_pdf(&pages, None)
}

/// Scanned image-only PDF fixture verifying OCR path and honest failure (`FR-103`, `§13 row 1`).
pub fn generate_scanned_image_only_pdf() -> Vec<u8> {
    let pages = vec![
        vec!["".to_string()],
        vec!["".to_string()],
        vec!["".to_string()],
    ];
    build_multi_page_pdf(&pages, Some("%EMC_SCANNED_IMAGE_ONLY"))
}

/// Corrupt PDF bytes (`FR-104`, `§13 row 4`).
pub fn generate_corrupt_pdf() -> Vec<u8> {
    b"%PDF-1.5\n%corrupt_truncated_xref_stream_without_trailer\n0 0 obj << /Broken".to_vec()
}

/// Non-PDF plaintext bytes (`FR-104`, `§13 row 4`).
pub fn generate_non_pdf_bytes() -> Vec<u8> {
    b"This is a plain text document, not a PDF file.\n".to_vec()
}

/// >300-page PDF fixture (305 pages) verifying `PAGE_LIMIT_EXCEEDED` without silent truncation (`FR-101`, `§13 row 3`).
pub fn generate_over_300_pages_pdf() -> Vec<u8> {
    let pages: Vec<Vec<String>> = (1..=305)
        .map(|p| {
            vec![format!(
                "Page {p} dense study text exceeding the 300-page MVP upload limit."
            )]
        })
        .collect();
    build_multi_page_pdf(&pages, None)
}

/// Non-English Spanish PDF fixture verifying `whatlang` detection & confirmation prompt (`FR-106`, `§13 row 9`).
pub fn generate_non_english_es_pdf() -> Vec<u8> {
    let pages = vec![vec![
        "# Capitulo 1: Fotosintesis en las Plantas".to_string(),
        "## Seccion 1: Reacciones Luminosas y Cloroplastos".to_string(),
        "La fotosintesis es el proceso biologico fundamental mediante el cual las plantas verdes transforman la energia solar en energia quimica almacenada en moleculas de glucosa.".to_string(),
        "Durante las reacciones dependientes de la luz, las membranas tilacoides capturan fotones del sol, dividen las moleculas de agua y liberan oxigeno hacia la atmosfera terrestre.".to_string(),
        "Posteriormente el ciclo de Calvin utiliza las moleculas portadoras de energia para fijar el dioxido de carbono y construir azucares esenciales para toda la vida vegetal.".to_string(),
    ]];
    build_multi_page_pdf(&pages, None)
}

/// Non-text blueprint / sheet music PDF fixture (<30 words, no scanned images -> `NON_TEXT_DOCUMENT`, `§13 row 6`).
pub fn generate_non_text_blueprint_pdf() -> Vec<u8> {
    let pages = vec![vec!["CAD DWG 1:50".to_string()]];
    build_multi_page_pdf(&pages, None)
}

/// 10 diverse domain PDFs for the M1 Gate Sampling Corpus (0 verbatim, >=90% faithfulness).
pub fn generate_m1_diverse_corpus() -> Vec<(&'static str, Vec<u8>)> {
    let specs: [(&str, &str, &str); 10] = [
        (
            "01_biology_photosynthesis.pdf",
            "Photosynthesis and Chloroplasts",
            "Inside plant chloroplasts, thylakoid membranes absorb solar photons to split water molecules, releasing oxygen while charging ATP and NADPH carriers for sugar synthesis in the Calvin cycle.",
        ),
        (
            "02_physics_thermodynamics.pdf",
            "Laws of Thermodynamics",
            "The first law of thermodynamics states that energy is conserved across heat and mechanical work, while the second law establishes that total entropy in an isolated system never decreases spontaneously.",
        ),
        (
            "03_chemistry_covalent_bonds.pdf",
            "Covalent and Ionic Bonding",
            "Atoms achieve stable valence electron shells either by sharing electron pairs in covalent bonds between nonmetals or by transferring electrons to create oppositely charged ions held by electrostatic attraction.",
        ),
        (
            "04_history_silk_road.pdf",
            "Silk Road Trade Networks",
            "Overland caravan routes connecting Chang'an to the Mediterranean carried silk, spices, papermaking techniques, astronomical texts, and diplomatic envoys across oasis cities for more than fifteen centuries.",
        ),
        (
            "05_mathematics_pythagorean.pdf",
            "Right Triangles and Vectors",
            "In any Euclidean right triangle, the squared hypotenuse equals the sum of the squared orthogonal legs, providing the metric foundation for vector norms, distance formulas, and trigonometric identities.",
        ),
        (
            "06_cs_hash_tables.pdf",
            "Hash Tables and Indexing",
            "Hash tables map arbitrary keys to fixed array buckets through deterministic hash functions, achieving constant average-time lookup while resolving collisions via separate chaining or open addressing.",
        ),
        (
            "07_literature_narrative_arc.pdf",
            "Classical Dramatic Structure",
            "Dramatic narratives typically progress from exposition and inciting incident through rising complications toward a decisive climax, followed by falling action and thematic resolution for the protagonist.",
        ),
        (
            "08_economics_supply_demand.pdf",
            "Market Equilibrium Pricing",
            "Competitive markets gravitate toward an equilibrium price where quantity demanded by buyers matches quantity supplied by producers, clearing shortages and surpluses through iterative price adjustments.",
        ),
        (
            "09_earth_science_plate_tectonics.pdf",
            "Plate Tectonics and Mantle Convection",
            "Rigid lithospheric plates glide slowly atop the ductile asthenosphere driven by mantle convection and slab pull, generating mid-ocean ridges at divergent boundaries and mountain arcs at subduction zones.",
        ),
        (
            "10_psychology_spaced_repetition.pdf",
            "Spaced Repetition and Memory Consolidation",
            "Distributing retrieval practice across expanding intervals strengthens hippocampal-to-neocortical memory consolidation far more effectively than massed cramming, dramatically reducing forgetting curves over weeks.",
        ),
    ];

    specs
        .into_iter()
        .map(|(filename, topic, body)| {
            let pages = vec![
                vec![
                    format!("# Chapter 1: Fundamentals of {topic}"),
                    format!("## Section 1: Core Principles of {topic}"),
                    body.to_string(),
                    format!(
                        "Learners studying {topic} connect underlying mechanisms to real observations by comparing causes, constraints, and measurable outcomes across experiments."
                    ),
                ],
                vec![
                    format!("# Chapter 2: Applications of {topic}"),
                    format!("## Section 2: Applied Systems in {topic}"),
                    format!(
                        "Practical mastery of {topic} requires explaining how system variables interact, predicting behavior under new conditions, and verifying claims against primary evidence."
                    ),
                    body.to_string(),
                ],
            ];
            (filename, build_multi_page_pdf(&pages, None))
        })
        .collect()
}
