// Stateless Vercel Serverless Function for E-Minecraft AI summarization & Librarian Q&A.
// Uses OpenAI (ChatGPT `gpt-4o-mini`) if `OPENAI_API_KEY` is set, or Gemini if `GEMINI_API_KEY` /
// `GOOGLE_API_KEY` is set in Vercel Environment Variables. Zero npm dependencies (Node 20+ fetch).

function detectArabic(text) {
  let ar = 0;
  let alpha = 0;
  for (const ch of text || '') {
    const code = ch.charCodeAt(0);
    const isAr =
      (code >= 0x0600 && code <= 0x06ff) ||
      (code >= 0x0750 && code <= 0x077f) ||
      (code >= 0x08a0 && code <= 0x08ff) ||
      (code >= 0xfb50 && code <= 0xfdff) ||
      (code >= 0xfe70 && code <= 0xfeff);
    if (isAr) {
      ar += 1;
      alpha += 1;
    } else if (/[A-Za-z]/.test(ch)) {
      alpha += 1;
    }
  }
  return ar >= 6 && ar * 5 >= Math.max(alpha, 1);
}

function parseLenientJson(raw) {
  const trimmed = String(raw || '').trim();
  try {
    return JSON.parse(trimmed);
  } catch (_) {}
  const stripped = trimmed
    .replace(/^```(?:json)?\s*/i, '')
    .replace(/\s*```$/i, '')
    .trim();
  try {
    return JSON.parse(stripped);
  } catch (_) {}
  const start = stripped.indexOf('{');
  const end = stripped.lastIndexOf('}');
  if (start >= 0 && end > start) {
    return JSON.parse(stripped.slice(start, end + 1));
  }
  throw new Error('Failed to parse LLM JSON output');
}

function getProviderConfig() {
  const providerPref = (process.env.EMC_LLM_PROVIDER || 'auto').toLowerCase();
  const openaiKey = (process.env.OPENAI_API_KEY || '').trim();
  const geminiKey = (process.env.GEMINI_API_KEY || process.env.GOOGLE_API_KEY || '').trim();
  const openaiModel = (process.env.EMC_OPENAI_MODEL || 'gpt-4o-mini').trim();
  const openaiBase = (process.env.EMC_OPENAI_BASE_URL || 'https://api.openai.com/v1')
    .trim()
    .replace(/\/+$/, '');
  const geminiModel = (process.env.EMC_GEMINI_MODEL || 'gemini-2.5-flash').trim();

  if ((providerPref === 'openai' || providerPref === 'chatgpt') && openaiKey) {
    return { provider: 'openai', apiKey: openaiKey, model: openaiModel, baseUrl: openaiBase };
  }
  if (providerPref === 'gemini' && geminiKey) {
    return { provider: 'gemini', apiKey: geminiKey, model: geminiModel };
  }
  if (openaiKey) {
    return { provider: 'openai', apiKey: openaiKey, model: openaiModel, baseUrl: openaiBase };
  }
  if (geminiKey) {
    return { provider: 'gemini', apiKey: geminiKey, model: geminiModel };
  }
  return null;
}

async function callOpenAiJson(cfg, systemPrompt, userPrompt) {
  const resp = await fetch(`${cfg.baseUrl}/chat/completions`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      Authorization: `Bearer ${cfg.apiKey}`,
    },
    body: JSON.stringify({
      model: cfg.model,
      temperature: 0.35,
      response_format: { type: 'json_object' },
      messages: [
        { role: 'system', content: systemPrompt },
        { role: 'user', content: userPrompt },
      ],
    }),
  });
  const data = await resp.json();
  if (!resp.ok) {
    throw new Error(`OpenAI HTTP ${resp.status}: ${JSON.stringify(data).slice(0, 240)}`);
  }
  const content = data?.choices?.[0]?.message?.content;
  if (!content) {
    throw new Error('OpenAI response missing content');
  }
  return parseLenientJson(content);
}

async function callGeminiJson(cfg, systemPrompt, userPrompt) {
  const models = [cfg.model];
  for (const fallback of ['gemini-2.5-flash', 'gemini-2.5-flash-lite', 'gemini-3-flash-preview']) {
    if (!models.includes(fallback)) models.push(fallback);
  }

  let lastErr = null;
  for (const model of models) {
    const url = `https://generativelanguage.googleapis.com/v1beta/models/${encodeURIComponent(
      model
    )}:generateContent`;
      const genConfig = {
        temperature: 0.2,
        responseMimeType: 'application/json',
      };
      if (model.startsWith('gemini-2.5-')) {
        genConfig.thinkingConfig = { thinkingBudget: 0 };
      }
      const resp = await fetch(url, {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          'x-goog-api-key': cfg.apiKey,
        },
        body: JSON.stringify({
          systemInstruction: { parts: [{ text: systemPrompt }] },
          contents: [{ role: 'user', parts: [{ text: userPrompt }] }],
          generationConfig: genConfig,
        }),
      });
    const data = await resp.json();
    if (!resp.ok) {
      lastErr = new Error(`Gemini (${model}) HTTP ${resp.status}: ${JSON.stringify(data).slice(0, 240)}`);
      continue;
    }
    const text = data?.candidates?.[0]?.content?.parts?.[0]?.text;
    if (!text) {
      lastErr = new Error(`Gemini (${model}) returned empty text`);
      continue;
    }
    return parseLenientJson(text);
  }
  throw lastErr || new Error('Gemini request failed');
}

async function callLlmJson(cfg, systemPrompt, userPrompt) {
  if (cfg.provider === 'openai') {
    return callOpenAiJson(cfg, systemPrompt, userPrompt);
  }
  return callGeminiJson(cfg, systemPrompt, userPrompt);
}

function buildSectionPrompts(heading, excerpt, pageStart, pageEnd, isArabic) {
  if (isArabic) {
    return {
      system:
        'أنت معلم خبير وودود تشرح مقطعاً من ملف PDF وتصمم له 3 أسئلة فهم عالية الجودة باللغة العربية الفصحى السلسة. ركّز على الأفكار العلمية أو التعليمية الرئيسية الجوهرية في النص وتجاهل تماماً التواريخ الإدارية أو أرقام الصفحات أو أسماء المؤلفين والأساتذة أو العناوين الهامشية أو النصوص المتكررة. ممنوع منعاً باتاً كتابة أي سؤال عن تاريخ الملف أو تاريخ المحاضرة أو رقم الصفحة أو اسم المؤلف أو عنوان الغلاف — يجب أن يختبر كل سؤال فهماً حقيقياً لمفهوم أو سبب ونتيجة أو قاعدة أو تطبيق عملي من محتوى الدرس نفسه. اشرح ولخّص فقط ما ورد فعلياً في نص ملف PDF، وأعد الصياغة بأسلوبك الخاص دون نسخ 6 كلمات متتالية حرفياً. كل سؤال يجب أن يكون واضحاً ومحدداً وله 4 خيارات منطقية وموجزة (إجابة واحدة صحيحة و3 بدائل منطقية خاطئة). وزّع موضع الإجابة الصحيحة عشوائياً بين الخيارات الأربعة (0 و1 و2 و3) ولا تذكر حروف الخيارات داخل نص التفسير. أرجع JSON صالحاً فقط.',
      user: `العنوان: ${heading}\nالصفحات: ${pageStart}–${pageEnd}\nمقتطف ملف PDF:\n"""\n${excerpt}\n"""\n\nأرجع JSON بالمفاتيح الدقيقة التالية (جميع القيم باللغة العربية الفصحى الواضحة):\n{\n  "title": "عنوان موجز وواضح من 3 إلى 6 كلمات بالعربية يعبر عن المفهوم التعليمي الرئيسي",\n  "grade_8": "شرح شيّق وواضح من 65 إلى 100 كلمة بالعربية الفصحى يلخّص الفكرة الرئيسية في هذا القسم بأسلوب مخاطبة مباشر وبصياغة جديدة",\n  "grade_5": "شرح أبسط من 45 إلى 70 كلمة بجمل عربية قصيرة وسهلة",\n  "eli5": "شرح مبسّط جداً من 30 إلى 50 كلمة يفهمه أي طالب فوراً",\n  "analogy": "تشبيه يومي ممتع يبدأ بعبارة: تخيّل الأمر مثل...",\n  "example": "مثال واقعي ملموس مبني على هذا الجزء من ملف PDF",\n  "connection_hook": "جملة مشجّعة قصيرة بالعربية لاكتشاف الجزء التالي",\n  "claims": ["حقيقة تعليمية رئيسية 1", "حقيقة تعليمية رئيسية 2", "حقيقة تعليمية رئيسية 3", "حقيقة تعليمية رئيسية 4"],\n  "questions": [\n    {\n      "question": "سؤال فهم عميق يختبر مفهوماً أو آلية أو علاقة سبب ونتيجة من محتوى الدرس (ممنوع الأسئلة عن التواريخ أو رقم الصفحة أو اسم الكاتب)؟",\n      "options": ["الخيار الأول", "الخيار الثاني", "الخيار الثالث", "الخيار الرابع"],\n      "correct_index": 2,\n      "explanations": ["لماذا هذا الخيار صحيح أو خاطئ", "لماذا هذا الخيار صحيح أو خاطئ", "لماذا هذا الخيار صحيح أو خاطئ", "لماذا هذا الخيار صحيح أو خاطئ"]\n    }\n  ]\n}\nقدم بالضبط 3 أسئلة فهم تعليمية حقيقية تختبر 3 أفكار رئيسية مختلفة من هذا القسم، مع تنويع correct_index بين 0 و1 و2 و3.`,
    };
  }
  return {
    system:
      "You are a brilliant, friendly tutor explaining a PDF section AND writing 3 high-quality multiple-choice comprehension questions in one unified JSON response. Focus strictly on the CORE educational concepts, mechanisms, definitions, cause-and-effect, and takeaways taught in the PDF excerpt — completely ignore document dates, lecture/slide dates, copyright years, page/slide numbers, author/professor/university names, course codes, or formatting metadata. NEVER write a question asking about a date, timestamp, deadline, document publication date, page number, slide number, author name, or file title — every single question MUST test real conceptual understanding (how something works, why it happens, what distinguishes two concepts, or how to apply a rule). Teach ONLY what is actually in the PDF excerpt in crystal-clear, natural English. Never copy 6+ consecutive words verbatim from the PDF. Every question must test a DIFFERENT core idea from this section with 4 realistic, concise options where EXACTLY ONE option (options[correct_index]) is 100% factually correct per the PDF and the other 3 options are clearly incorrect (never ambiguous or overlapping, never 'All of the above'). Double-check that correct_index points to the exact right option string before responding. Vary correct_index across 0, 1, 2, and 3 and NEVER mention option letters (A/B/C/D) inside explanation strings. Return ONLY valid JSON.",
    user: `Section Heading: ${heading}\nPages: ${pageStart}–${pageEnd}\nPDF Excerpt:\n"""\n${excerpt}\n"""\n\nReturn JSON with exact keys:\n{\n  "title": "Crisp 3-6 word topic title capturing the main educational concept",\n  "grade_8": "Clear, engaging 70-100 word explanation directly teaching the main concepts of this PDF section (address the learner with 'you', use fresh wording, max 110 words)",\n  "grade_5": "Simpler 50-75 word explanation using short, everyday sentences",\n  "eli5": "Super simple 35-55 word explanation anyone can grasp immediately",\n  "analogy": "One vivid everyday analogy starting with 'Think of it like...'",\n  "example": "One concrete real-world example grounded in this PDF section",\n  "connection_hook": "One short encouraging sentence about what to discover next",\n  "claims": [\n    "Clear 1-sentence core takeaway #1",\n    "Clear 1-sentence core takeaway #2",\n    "Clear 1-sentence core takeaway #3",\n    "Clear 1-sentence core takeaway #4"\n  ],\n  "questions": [\n    {\n      "question": "Conceptual comprehension question testing understanding/cause-and-effect/application (NEVER about dates, page numbers, or author metadata)?",\n      "options": ["Choice 1", "Choice 2", "Choice 3", "Choice 4"],\n      "correct_index": 2,\n      "explanations": ["Why this choice is right/wrong", "Why this choice is right/wrong", "Why this choice is right/wrong", "Why this choice is right/wrong"]\n    }\n  ]\n}\nProvide exactly 3 DISTINCT conceptual questions testing 3 DIFFERENT main ideas from this section (no date/metadata trivia), varying correct_index across 0, 1, 2, and 3.`,
  };
}

function isTrivialDateOrMetadataQuestion(q) {
  if (!q || typeof q.question !== 'string') return true;
  const text = q.question.toLowerCase().trim();
  const trivialPatterns = [
    /\bwhat\s+(is\s+the\s+)?date\b/,
    /\bon\s+what\s+date\b/,
    /\bwhich\s+date\b/,
    /\bwhat\s+day\b/,
    /\bwhat\s+month\b/,
    /\bwhat\s+year\s+was\s+(this|the)\s+(document|pdf|file|paper|lecture|slide|report|article|book|edition)\b/,
    /\bwhen\s+was\s+(this|the)\s+(document|pdf|file|paper|lecture|slide|report|version)\b/,
    /\bpublication\s+date\b/,
    /\bdate\s+of\s+(this|the)\s+(document|pdf|lecture|slide|report|publication|submission)\b/,
    /\bwhat\s+page\b/,
    /\bwhich\s+page\b/,
    /\bpage\s+number\b/,
    /\bslide\s+number\b/,
    /\bcourse\s+code\b/,
    /\bwho\s+(wrote|authored|prepared|presented|created)\s+(this|the)\s+(document|pdf|slide|lecture|file)\b/,
    /\bwhat\s+is\s+the\s+(title|author|date)\s+of\s+(this|the)\s+(document|pdf|file)\b/,
    /تاريخ\s+(النشر|الملف|المستند|المحاضرة|الإصدار|التسليم)/,
    /ما\s+(هو\s+)?تاريخ\b/,
    /في\s+أي\s+(تاريخ|يوم|صفحة)/,
    /رقم\s+(الصفحة|الشريحة)/,
    /اسم\s+(المؤلف|الكاتب|الملف)/,
  ];
  if (trivialPatterns.some((re) => re.test(text))) {
    return true;
  }
  // Also reject questions whose 4 options are mostly raw calendar dates or standalone 4-digit years
  if (Array.isArray(q.options) && q.options.length === 4) {
    const dateLikeCount = q.options.filter((opt) => {
      const s = String(opt || '').trim();
      return (
        /^(19|20)\d{2}$/.test(s) ||
        /^\d{1,2}[\/\-\.]\d{1,2}[\/\-\.]\d{2,4}$/.test(s) ||
        /^(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\s+\d{1,2}(,?\s+\d{4})?$/i.test(s) ||
        /^\d{1,2}\s+(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*(\s+\d{4})?$/i.test(s)
      );
    }).length;
    if (dateLikeCount >= 3) {
      return true;
    }
  }
  return false;
}

function shuffleQuizQuestions(questions) {
  if (!Array.isArray(questions)) return questions;
  const filtered = questions.filter((q) => !isTrivialDateOrMetadataQuestion(q));
  const pool = filtered.length > 0 ? filtered : questions;
  // Create a shuffled bag of target slots [0,1,2,3] so every 3-question set spreads across A/B/C/D
  const slotBag = [0, 1, 2, 3];
  for (let i = slotBag.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [slotBag[i], slotBag[j]] = [slotBag[j], slotBag[i]];
  }
  return pool.map((q, qIdx) => {
    if (!q || !Array.isArray(q.options) || q.options.length !== 4) return q;
    const origCorrect = Number(q.correct_index);
    if (!Number.isInteger(origCorrect) || origCorrect < 0 || origCorrect >= 4) return q;

    const expls = Array.isArray(q.explanations) && q.explanations.length === 4
      ? q.explanations
      : q.options.map((_, i) => (i === origCorrect ? 'Correct!' : 'Not quite.'));

    const correctPair = { opt: q.options[origCorrect], expl: expls[origCorrect] };
    const distractors = [];
    for (let i = 0; i < 4; i++) {
      if (i !== origCorrect) distractors.push({ opt: q.options[i], expl: expls[i] });
    }
    for (let i = distractors.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [distractors[i], distractors[j]] = [distractors[j], distractors[i]];
    }

    const targetSlot = slotBag[qIdx % 4];
    const newOptions = [];
    const newExpls = [];
    let dIdx = 0;
    for (let slot = 0; slot < 4; slot++) {
      if (slot === targetSlot) {
        newOptions.push(correctPair.opt);
        newExpls.push(correctPair.expl);
      } else {
        newOptions.push(distractors[dIdx].opt);
        newExpls.push(distractors[dIdx].expl);
        dIdx += 1;
      }
    }
    return {
      ...q,
      options: newOptions,
      correct_index: targetSlot,
      explanations: newExpls,
    };
  });
}

module.exports = async function handler(req, res) {
  res.setHeader('Cache-Control', 'no-store');

  if (req.method === 'GET') {
    const cfg = getProviderConfig();
    return res.status(200).json({
      ok: true,
      ai_enabled: Boolean(cfg),
      provider: cfg ? cfg.provider : 'none',
      model: cfg ? cfg.model : null,
    });
  }

  if (req.method !== 'POST') {
    return res.status(405).json({ ok: false, error: 'Method not allowed' });
  }

  const cfg = getProviderConfig();
  if (!cfg) {
    return res.status(503).json({
      ok: false,
      ai_enabled: false,
      error: 'No OPENAI_API_KEY or GEMINI_API_KEY configured in Vercel Environment Variables.',
    });
  }

  try {
    const body = typeof req.body === 'string' ? JSON.parse(req.body) : req.body || {};
    const mode = body.mode || 'summarize';

    if (mode === 'ask') {
      const title = String(body.title || 'This Concept').slice(0, 120);
      const excerpt = String(body.excerpt || '').slice(0, 4200);
      const question = String(body.question || '').slice(0, 400);
      const isArabic = detectArabic(question) || detectArabic(excerpt);
      const sys = isArabic
        ? 'أنت أمين مكتبة تعليمي تجيب بدقة واختصار بالعربية الفصحى استناداً فقط إلى مقتطف ملف PDF المقدم. أرجع JSON يحتوي على {"answer":"...","refused":false}.'
        : 'You are a helpful study librarian answering questions strictly from the provided PDF excerpt in 2-4 clear sentences. If the excerpt does not cover the question, politely say so and set refused: true. Return ONLY JSON: {"answer":"...","refused":false}.';
      const usr = `Topic: ${title}\nPDF Excerpt:\n"""\n${excerpt}\n"""\nLearner Question: ${question}`;
      const result = await callLlmJson(cfg, sys, usr);
      return res.status(200).json({ ok: true, provider: cfg.provider, result });
    }

    const heading = String(body.heading || 'Study Section').slice(0, 120);
    const excerpt = String(body.excerpt || '').trim().slice(0, 4200);
    const pageStart = Number(body.page_start) || 1;
    const pageEnd = Number(body.page_end) || pageStart;

    if (!excerpt) {
      return res.status(400).json({ ok: false, error: 'Missing excerpt' });
    }

    const isArabic = body.language === 'ar' || detectArabic(excerpt) || detectArabic(heading);
    const { system, user } = buildSectionPrompts(heading, excerpt, pageStart, pageEnd, isArabic);
    const result = await callLlmJson(cfg, system, user);
    if (result && Array.isArray(result.questions)) {
      result.questions = shuffleQuizQuestions(result.questions);
    }

    return res.status(200).json({
      ok: true,
      provider: cfg.provider,
      model: cfg.model,
      result,
    });
  } catch (err) {
    return res.status(502).json({
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
