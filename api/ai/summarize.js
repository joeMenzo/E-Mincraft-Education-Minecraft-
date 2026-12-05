// Stateless Vercel Serverless Function for E-Minecraft AI summarization & Librarian Q&A.
// Uses Google AI Studio (Gemini 4 Hydrogen Medium + Gemini Flash / Gemma failover) when
// `GEMINI_API_KEY` / `GOOGLE_API_KEY` is configured, or OpenAI (`gpt-4o-mini`) when
// `OPENAI_API_KEY` is configured in Vercel Environment Variables. Zero npm dependencies (Node 20+ fetch).

// Per-warm-instance cooldown map so a model that just returned HTTP 429 is skipped immediately
// instead of burning timeout budget on subsequent requests.
const modelCooldownUntil = new Map();
const COOLDOWN_MS = 90_000;
let cachedDiscoveredModels = null;
let cachedDiscoveredAt = 0;
const DISCOVERY_TTL_MS = 10 * 60_000;

async function discoverGoogleModels(apiKey) {
  const now = Date.now();
  if (cachedDiscoveredModels && now - cachedDiscoveredAt < DISCOVERY_TTL_MS) {
    return cachedDiscoveredModels;
  }
  try {
    const resp = await fetch('https://generativelanguage.googleapis.com/v1beta/models?pageSize=100', {
      headers: { 'x-goog-api-key': apiKey },
    });
    if (!resp.ok) return [];
    const data = await resp.json();
    const excludeRe =
      /(embedding|aqa|imagen|veo|tts|audio|live|image|robotics|computer-use|deep-research|vision|transcribe|thinking-exp|pro-vision)/i;
    const raw = (data?.models || [])
      .filter(
        (m) =>
          Array.isArray(m?.supportedGenerationMethods) &&
          m.supportedGenerationMethods.includes('generateContent')
      )
      .map((m) => String(m.name || '').replace(/^models\//, ''))
      .filter((id) => id && /^(gemini-|gemma-)/i.test(id) && !excludeRe.test(id));

    // Rank: Gemini 4 Hydrogen first, then flash/flash-lite, then larger gemma models
    const score = (id) => {
      const l = id.toLowerCase();
      if (l === 'gemini-4-hydrogen') return 110;
      if (l === 'gemini-2.5-flash') return 100;
      if (l === 'gemini-2.5-flash-lite') return 98;
      if (l.includes('flash-lite')) return 95;
      if (l.includes('flash') && !l.includes('exp')) return 92;
      if (l.startsWith('gemma-4') && (l.includes('31b') || l.includes('26b') || l.includes('27b'))) return 88;
      if (l.startsWith('gemma-3-27b')) return 86;
      if (l.startsWith('gemma-4') || l.startsWith('gemma-3-12b')) return 84;
      if (l.startsWith('gemma-')) return 78;
      if (l.includes('flash')) return 75;
      if (l.includes('pro')) return 40;
      return 50;
    };
    raw.sort((a, b) => score(b) - score(a));
    cachedDiscoveredModels = raw;
    cachedDiscoveredAt = now;
    return raw;
  } catch (_) {
    return [];
  }
}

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

function cleanExcerptForAi(raw, maxChars = 4200) {
  const cleanedLines = String(raw || '')
    .replace(/[\x00-\x08\x0b\x0c\x0e-\x1f\uFFFD]/g, ' ')
    // Repair lopdf font-encoded bullet glyphs like "Study 001 Plan 001 Write"
    .replace(/(?<=[A-Za-z])\s+001\s+(?=[A-Za-z])/g, ' • ')
    .split(/\r?\n/)
    .map((line) => line.replace(/_{4,}/g, ' ').replace(/\s+/g, ' ').trim())
    .filter((line) => {
      if (!line) return false;
      const lower = line.toLowerCase();
      if (lower === 'name:' || lower === 'class:' || /^name:\s*class:?$/i.test(lower)) {
        return false;
      }
      return true;
    });
  return cleanedLines.join('\n').slice(0, maxChars);
}

function parseLenientJson(raw) {
  const trimmed = String(raw || '').trim();
  const tryParse = (s) => {
    try {
      return JSON.parse(s);
    } catch (_) {
      // Repair common LLM trailing commas before ] or }
      try {
        return JSON.parse(s.replace(/,\s*([}\]])/g, '$1'));
      } catch (__) {
        return null;
      }
    }
  };

  let parsed = tryParse(trimmed);
  if (parsed !== null) return parsed;

  const stripped = trimmed
    .replace(/^```(?:json)?\s*/i, '')
    .replace(/\s*```$/i, '')
    .trim();
  parsed = tryParse(stripped);
  if (parsed !== null) return parsed;

  // Try balanced outer `{ ... }`
  const objStart = stripped.indexOf('{');
  const objEnd = stripped.lastIndexOf('}');
  if (objStart >= 0 && objEnd > objStart) {
    parsed = tryParse(stripped.slice(objStart, objEnd + 1));
    if (parsed !== null) return parsed;
  }

  // Try outer `[ ... ]`
  const arrStart = stripped.indexOf('[');
  const arrEnd = stripped.lastIndexOf(']');
  if (arrStart >= 0 && arrEnd > arrStart) {
    parsed = tryParse(stripped.slice(arrStart, arrEnd + 1));
    if (parsed !== null) return parsed;
  }

  throw new Error('Failed to parse LLM JSON output');
}

function normalizeThinkingLevel(raw) {
  const level = String(raw || 'MEDIUM').trim().toUpperCase();
  if (level === 'LOW' || level === 'MEDIUM' || level === 'HIGH' || level === 'XHIGH') {
    return level;
  }
  return 'MEDIUM';
}

function getProviderConfig() {
  const providerPref = (process.env.EMC_LLM_PROVIDER || 'auto').toLowerCase();
  const openaiKey = (process.env.OPENAI_API_KEY || '').trim();
  const geminiKey = (process.env.GEMINI_API_KEY || process.env.GOOGLE_API_KEY || '').trim();
  const openaiModel = (process.env.EMC_OPENAI_MODEL || 'gpt-4o-mini').trim();
  const openaiBase = (process.env.EMC_OPENAI_BASE_URL || 'https://api.openai.com/v1')
    .trim()
    .replace(/\/+$/, '');
  const geminiModel = (
    process.env.EMC_GEMINI_MODEL ||
    process.env.EMC_LLM_LARGE_MODEL ||
    'gemini-4-hydrogen'
  ).trim();
  const thinkingLevel = normalizeThinkingLevel(process.env.EMC_GEMINI_THINKING_LEVEL || 'MEDIUM');

  if ((providerPref === 'openai' || providerPref === 'chatgpt') && openaiKey) {
    return { provider: 'openai', apiKey: openaiKey, model: openaiModel, baseUrl: openaiBase };
  }
  if (providerPref === 'gemini' && geminiKey) {
    return { provider: 'gemini', apiKey: geminiKey, model: geminiModel, thinkingLevel };
  }
  if (openaiKey) {
    return { provider: 'openai', apiKey: openaiKey, model: openaiModel, baseUrl: openaiBase };
  }
  if (geminiKey) {
    return { provider: 'gemini', apiKey: geminiKey, model: geminiModel, thinkingLevel };
  }
  return null;
}

async function callOpenAiJson(cfg, systemPrompt, userPrompt, maxTokens = 2048) {
  const resp = await fetch(`${cfg.baseUrl}/chat/completions`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      Authorization: `Bearer ${cfg.apiKey}`,
    },
    body: JSON.stringify({
      model: cfg.model,
      temperature: 0.2,
      max_tokens: maxTokens,
      response_format: { type: 'json_object' },
      messages: [
        { role: 'system', content: systemPrompt },
        { role: 'user', content: userPrompt },
      ],
    }),
  });
  const data = await resp.json();
  if (!resp.ok) {
    const err = new Error(`OpenAI HTTP ${resp.status}: ${JSON.stringify(data).slice(0, 240)}`);
    err.httpStatus = resp.status;
    throw err;
  }
  const content = data?.choices?.[0]?.message?.content;
  if (!content) {
    throw new Error('OpenAI response missing content');
  }
  return { data: parseLenientJson(content), model: cfg.model };
}

async function callGeminiJson(cfg, systemPrompt, userPrompt, maxTokens = 2400) {
  const seedModels = [
    cfg.model,
    'gemini-4-hydrogen',
    'gemini-2.5-flash',
    'gemini-2.5-flash-lite',
    'gemini-3-flash-preview',
    'gemini-3.1-flash-lite-preview',
    'gemma-3-27b-it',
    'gemma-3-12b-it',
  ];
  const discovered = await discoverGoogleModels(cfg.apiKey);
  const models = [];
  for (const m of [...seedModels, ...discovered]) {
    if (m && !models.includes(m)) models.push(m);
  }
  // Cap total candidates per request so we stay well within Vercel's serverless timeout
  const bounded = models.slice(0, 12);

  const now = Date.now();
  const activeModels = bounded.filter((m) => (modelCooldownUntil.get(m) || 0) <= now);
  const tryOrder = activeModels.length > 0 ? activeModels : bounded;

  let lastErr = null;
  let sawQuota = false;
  const attempts = [];

  for (const model of tryOrder) {
    const isGemma = model.startsWith('gemma-');
    const url = `https://generativelanguage.googleapis.com/v1beta/models/${encodeURIComponent(
      model
    )}:generateContent`;

    const buildPayload = (plainPromptMode) => {
      const isGemini4 = model.startsWith('gemini-4-');
      const genConfig = {
        temperature: 0.2,
        maxOutputTokens: isGemini4 ? Math.max(maxTokens, 4096) : maxTokens,
      };
      if (isGemini4) {
        genConfig.thinkingConfig = {
          thinkingLevel: normalizeThinkingLevel(cfg.thinkingLevel || 'MEDIUM'),
        };
      }
      if (!plainPromptMode) {
        genConfig.responseMimeType = 'application/json';
        if (model.startsWith('gemini-2.5-')) {
          genConfig.thinkingConfig = { thinkingBudget: 0 };
        }
      }
      if (plainPromptMode) {
        return {
          contents: [
            {
              role: 'user',
              parts: [
                {
                  text: `${systemPrompt}\n\nIMPORTANT: Reply with ONLY a single valid JSON object. Do not include markdown fences, commentary, or any text outside the JSON.\n\n${userPrompt}`,
                },
              ],
            },
          ],
          generationConfig: genConfig,
        };
      }
      return {
        systemInstruction: { parts: [{ text: systemPrompt }] },
        contents: [{ role: 'user', parts: [{ text: userPrompt }] }],
        generationConfig: genConfig,
      };
    };

    try {
      let resp = await fetch(url, {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          'x-goog-api-key': cfg.apiKey,
        },
        body: JSON.stringify(buildPayload(isGemma)),
      });
      let data = await resp.json();

      // If a non-Gemma model rejects systemInstruction/responseMimeType with 400, retry in plain prompt mode
      if (!resp.ok && resp.status === 400 && !isGemma) {
        resp = await fetch(url, {
          method: 'POST',
          headers: {
            'Content-Type': 'application/json',
            'x-goog-api-key': cfg.apiKey,
          },
          body: JSON.stringify(buildPayload(true)),
        });
        data = await resp.json();
      }

      if (!resp.ok) {
        attempts.push(`${model}:${resp.status}`);
        if (resp.status === 429) {
          sawQuota = true;
          modelCooldownUntil.set(model, Date.now() + COOLDOWN_MS);
        } else if (resp.status === 404) {
          modelCooldownUntil.set(model, Date.now() + 10 * 60_000);
        }
        lastErr = new Error(
          `Gemini (${model}) HTTP ${resp.status}: ${JSON.stringify(data).slice(0, 180)} [tried: ${attempts.join(', ')}]`
        );
        lastErr.httpStatus = resp.status;
        continue;
      }
      const parts = data?.candidates?.[0]?.content?.parts || [];
      const text = parts
        .filter((p) => !p?.thought)
        .map((p) => p?.text || '')
        .join('')
        .trim();
      if (!text) {
        attempts.push(`${model}:empty`);
        lastErr = new Error(`Gemini (${model}) returned empty text [tried: ${attempts.join(', ')}]`);
        continue;
      }
      const parsed = parseLenientJson(text);
      return { data: parsed, model };
    } catch (err) {
      attempts.push(`${model}:err`);
      lastErr = err instanceof Error ? err : new Error(String(err));
      continue;
    }
  }

  const finalErr = lastErr || new Error(`Gemini request failed [tried: ${attempts.join(', ')}]`);
  if (sawQuota) {
    finalErr.httpStatus = 429;
  }
  throw finalErr;
}

async function callLlmJson(cfg, systemPrompt, userPrompt, maxTokens = 2400) {
  if (cfg.provider === 'openai') {
    return callOpenAiJson(cfg, systemPrompt, userPrompt, maxTokens);
  }
  return callGeminiJson(cfg, systemPrompt, userPrompt, maxTokens);
}

function buildSectionPrompts(heading, excerpt, pageStart, pageEnd, isArabic) {
  if (isArabic) {
    return {
      system:
        'أنت معلم خبير وودود تشرح مقطعاً من ملف PDF وتصمم له 3 أسئلة فهم عالية الجودة باللغة العربية الفصحى السلسة. ركّز على الأفكار العلمية أو التعليمية الرئيسية الجوهرية في النص وتجاهل تماماً التواريخ الإدارية أو أرقام الصفحات أو أسماء المؤلفين والمدارس أو الترويسات المتكررة في أعلى وأسفل الصفحات. ممنوع منعاً باتاً كتابة أي سؤال عن تاريخ الملف أو رقم الصفحة أو اسم المدرسة أو الترويسة — يجب أن يختبر كل سؤال فهماً حقيقياً لمفهوم أو سبب ونتيجة أو مقارنة أو قاعدة أو تطبيق عملي من محتوى الدرس نفسه. اشرح ولخّص فقط ما ورد فعلياً في نص ملف PDF، وأعد الصياغة بأسلوبك الخاص. كل سؤال يجب أن يكون واضحاً ومحدداً وله 4 خيارات منطقية وموجزة (إجابة واحدة صحيحة 100% و3 بدائل منطقية خاطئة). وزّع موضع الإجابة الصحيحة عشوائياً بين الخيارات الأربعة (0 و1 و2 و3) ولا تذكر حروف الخيارات داخل نص التفسير. أرجع JSON صالحاً فقط.',
      user: `العنوان: ${heading}\nالصفحات: ${pageStart}–${pageEnd}\nمقتطف ملف PDF:\n"""\n${excerpt}\n"""\n\nأرجع JSON بالمفاتيح الدقيقة التالية (جميع القيم باللغة العربية الفصحى الواضحة):\n{\n  "title": "عنوان موجز وواضح من 3 إلى 6 كلمات بالعربية يعبر عن المفهوم التعليمي الرئيسي",\n  "grade_8": "شرح شيّق وواضح من 65 إلى 100 كلمة بالعربية الفصحى يلخّص الفكرة الرئيسية في هذا القسم بأسلوب مخاطبة مباشر وبصياغة جديدة",\n  "grade_5": "شرح أبسط من 45 إلى 70 كلمة بجمل عربية قصيرة وسهلة",\n  "eli5": "شرح مبسّط جداً من 30 إلى 50 كلمة يفهمه أي طالب فوراً",\n  "analogy": "تشبيه يومي ممتع يبدأ بعبارة: تخيّل الأمر مثل...",\n  "example": "مثال واقعي ملموس مبني على هذا الجزء من ملف PDF",\n  "connection_hook": "جملة مشجّعة قصيرة بالعربية لاكتشاف الجزء التالي",\n  "claims": ["حقيقة تعليمية رئيسية 1", "حقيقة تعليمية رئيسية 2", "حقيقة تعليمية رئيسية 3", "حقيقة تعليمية رئيسية 4"],\n  "questions": [\n    {\n      "question": "سؤال فهم عميق يختبر مفهوماً أو آلية أو مقارنة أو علاقة سبب ونتيجة من محتوى الدرس؟",\n      "options": ["الخيار الأول", "الخيار الثاني", "الخيار الثالث", "الخيار الرابع"],\n      "correct_index": 2,\n      "explanations": ["لماذا هذا الخيار صحيح أو خاطئ", "لماذا هذا الخيار صحيح أو خاطئ", "لماذا هذا الخيار صحيح أو خاطئ", "لماذا هذا الخيار صحيح أو خاطئ"]\n    }\n  ]\n}\nقدم بالضبط 3 أسئلة فهم تعليمية حقيقية تختبر 3 أفكار رئيسية مختلفة من هذا القسم، مع تنويع correct_index بين 0 و1 و2 و3.`,
    };
  }
  return {
    system:
      "You are a brilliant, friendly tutor explaining a PDF section AND writing 3 high-quality multiple-choice comprehension questions in one unified JSON response. Focus strictly on the CORE educational concepts, definitions, comparisons, causes/effects, examples, and takeaways taught in the PDF excerpt — completely ignore repeating page headers/footers, school names, document dates, page numbers, author names, worksheet blanks, or formatting metadata. NEVER write a question asking about a date, page number, author/school name, or file title — every single question MUST test real conceptual understanding from the actual lesson content. Teach ONLY what is actually in the PDF excerpt in crystal-clear, natural English. Never copy 6+ consecutive words verbatim from the PDF. Every question must test a DIFFERENT core idea from this section with 4 realistic, concise options where EXACTLY ONE option (options[correct_index]) is 100% factually correct per the PDF and the other 3 options are clearly incorrect (never ambiguous or overlapping, never 'All of the above'). Double-check that correct_index points to the exact right option string before responding. Vary correct_index across 0, 1, 2, and 3 and NEVER mention option letters (A/B/C/D) inside explanation strings. Return ONLY valid JSON.",
    user: `Section Heading: ${heading}\nPages: ${pageStart}–${pageEnd}\nPDF Excerpt:\n"""\n${excerpt}\n"""\n\nReturn JSON with exact keys:\n{\n  "title": "Crisp 3-6 word topic title capturing the main educational concept",\n  "grade_8": "Clear, engaging 70-100 word explanation directly teaching the main concepts of this PDF section (address the learner with 'you', use fresh wording, max 110 words)",\n  "grade_5": "Simpler 50-75 word explanation using short, everyday sentences",\n  "eli5": "Super simple 35-55 word explanation anyone can grasp immediately",\n  "analogy": "One vivid everyday analogy starting with 'Think of it like...'",\n  "example": "One concrete real-world example grounded in this PDF section",\n  "connection_hook": "One short encouraging sentence about what to discover next",\n  "claims": [\n    "Clear 1-sentence core takeaway #1",\n    "Clear 1-sentence core takeaway #2",\n    "Clear 1-sentence core takeaway #3",\n    "Clear 1-sentence core takeaway #4"\n  ],\n  "questions": [\n    {\n      "question": "Conceptual comprehension question testing understanding/cause-and-effect/comparison/application (NEVER about dates, headers, page numbers, or metadata)?",\n      "options": ["Choice 1", "Choice 2", "Choice 3", "Choice 4"],\n      "correct_index": 2,\n      "explanations": ["Why this choice is right/wrong", "Why this choice is right/wrong", "Why this choice is right/wrong", "Why this choice is right/wrong"]\n    }\n  ]\n}\nProvide exactly 3 DISTINCT conceptual questions testing 3 DIFFERENT main ideas from this section (no date/metadata trivia), varying correct_index across 0, 1, 2, and 3.`,
  };
}

function buildBatchPrompts(sections, isArabic) {
  const blocks = sections
    .map(
      (s, i) =>
        `=== SECTION ${i + 1} (id: "${s.id}", heading: "${s.heading}", pages: ${s.page_start}-${s.page_end}) ===\n${s.excerpt}`
    )
    .join('\n\n');

  if (isArabic) {
    return {
      system:
        'أنت معلم خبير وودود تلخّص عدة أقسام من ملف PDF وتصمم لكل قسم 3 أسئلة فهم عالية الجودة باللغة العربية الفصحى السلسة في استجابة JSON واحدة. تجاهل تماماً الترويسات المتكررة وأرقام الصفحات والتواريخ الإدارية وأسماء المدارس أو المؤلفين. كل سؤال يجب أن يختبر فهماً حقيقياً لمحتوى الدرس نفسه وله 4 خيارات واضحة (خيار واحد صحيح 100% فقط) مع تنويع correct_index بين 0 و1 و2 و3 وعدم ذكر حروف الخيارات في التفسيرات. أرجع JSON صالحاً فقط.',
      user: `${blocks}\n\nأرجع JSON بالشكل الدقيق التالي مع عنصر واحد لكل قسم بنفس قيمة "id":\n{\n  "sections": [\n    {\n      "id": "نفس معرف القسم",\n      "title": "عنوان موجز من 3 إلى 6 كلمات يعبر عن موضوع القسم",\n      "grade_8": "شرح واضح من 60 إلى 95 كلمة يلخص الأفكار الرئيسية للقسم",\n      "grade_5": "شرح أبسط من 40 إلى 65 كلمة",\n      "eli5": "شرح سريع ومبسط جداً من 25 إلى 45 كلمة",\n      "analogy": "تشبيه يومي يبدأ بعبارة: تخيّل الأمر مثل...",\n      "example": "مثال ملموس من هذا القسم",\n      "connection_hook": "جملة قصيرة مشجعة للجزء التالي",\n      "claims": ["فكرة رئيسية 1", "فكرة رئيسية 2", "فكرة رئيسية 3"],\n      "questions": [\n        {\n          "question": "سؤال فهم حقيقي من محتوى هذا القسم؟",\n          "options": ["خيار 1", "خيار 2", "خيار 3", "خيار 4"],\n          "correct_index": 1,\n          "explanations": ["تفسير 1", "تفسير 2", "تفسير 3", "تفسير 4"]\n        }\n      ]\n    }\n  ]\n}\nأضف بالضبط 3 أسئلة فهم مختلفة لكل قسم (بدون أسئلة عن التواريخ أو الترويسات).`,
    };
  }

  return {
    system:
      "You are a brilliant, friendly tutor summarizing multiple PDF sections AND writing 3 high-quality multiple-choice comprehension questions for EACH section in one unified JSON response. Focus strictly on the CORE educational concepts, definitions, comparisons, causes/effects, and examples taught in each section — completely ignore repeating page headers/footers, school names, document dates, page numbers, worksheet blanks, or formatting metadata. NEVER ask about dates, page numbers, headers, or metadata. Every question must test a DIFFERENT real idea from that section with 4 concise options where EXACTLY ONE option (options[correct_index]) is 100% factually correct per the PDF and the other 3 are clearly incorrect. Double-check that correct_index matches the right option string. Vary correct_index across 0, 1, 2, and 3 and NEVER mention option letters (A/B/C/D) in explanations. Return ONLY valid JSON.",
    user: `${blocks}\n\nReturn a single JSON object with exact shape (one entry per section, keeping the exact "id"):\n{\n  "sections": [\n    {\n      "id": "exact section id",\n      "title": "Crisp 3-6 word topic title for this section",\n      "grade_8": "Clear, engaging 60-95 word explanation teaching the main concepts of this section (use 'you', fresh wording)",\n      "grade_5": "Simpler 40-65 word explanation in short sentences",\n      "eli5": "Super simple 25-45 word explanation anyone can grasp immediately",\n      "analogy": "One vivid analogy starting with 'Think of it like...'",\n      "example": "One concrete real-world example grounded in this section",\n      "connection_hook": "One short encouraging sentence about what comes next",\n      "claims": ["Key takeaway 1", "Key takeaway 2", "Key takeaway 3"],\n      "questions": [\n        {\n          "question": "Conceptual question testing real understanding of this section?",\n          "options": ["Choice 1", "Choice 2", "Choice 3", "Choice 4"],\n          "correct_index": 1,\n          "explanations": ["Why right/wrong", "Why right/wrong", "Why right/wrong", "Why right/wrong"]\n        }\n      ]\n    }\n  ]\n}\nProvide exactly 3 DISTINCT conceptual questions per section (no date/header/metadata trivia), varying correct_index across 0, 1, 2, and 3.`,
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
  if (Array.isArray(q.options) && q.options.length === 4) {
    const dateLikeCount = q.options.filter((opt) => {
      const s = String(opt || '').trim();
      return (
        /^(19|20)\d{2}$/.test(s) ||
        /^\d{1,2}[\/\-\.]\d{1,2}[\/\-\.]\d{2,4}$/.test(s) ||
        /^(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\s+\d{1,2}(,?\s+\d{4})?$/i.test(
          s
        ) ||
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
  const slotBag = [0, 1, 2, 3];
  for (let i = slotBag.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [slotBag[i], slotBag[j]] = [slotBag[j], slotBag[i]];
  }
  return pool.map((q, qIdx) => {
    if (!q || !Array.isArray(q.options) || q.options.length !== 4) return q;
    const origCorrect = Number(q.correct_index);
    if (!Number.isInteger(origCorrect) || origCorrect < 0 || origCorrect >= 4) return q;

    const expls =
      Array.isArray(q.explanations) && q.explanations.length === 4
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
    const out = {
      ok: true,
      ai_enabled: Boolean(cfg),
      provider: cfg ? cfg.provider : 'none',
      model: cfg ? cfg.model : null,
      thinking_level: cfg && cfg.provider === 'gemini' ? cfg.thinkingLevel : null,
    };
    if (cfg && cfg.provider === 'gemini' && req.query && req.query.models === '1') {
      out.discovered_models = await discoverGoogleModels(cfg.apiKey);
    }
    return res.status(200).json(out);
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
      const excerpt = cleanExcerptForAi(body.excerpt || '', 4200);
      const question = String(body.question || '').slice(0, 400);
      const isArabic = detectArabic(question) || detectArabic(excerpt);
      const sys = isArabic
        ? 'أنت أمين مكتبة تعليمي تجيب بدقة واختصار بالعربية الفصحى استناداً فقط إلى مقتطف ملف PDF المقدم. أرجع JSON يحتوي على {"answer":"...","refused":false}.'
        : 'You are a helpful study librarian answering questions strictly from the provided PDF excerpt in 2-4 clear sentences. If the excerpt does not cover the question, politely say so and set refused: true. Return ONLY JSON: {"answer":"...","refused":false}.';
      const usr = `Topic: ${title}\nPDF Excerpt:\n"""\n${excerpt}\n"""\nLearner Question: ${question}`;
      const { data: result, model } = await callLlmJson(cfg, sys, usr, 800);
      return res.status(200).json({ ok: true, provider: cfg.provider, model, result });
    }

    if (mode === 'summarize_batch') {
      const rawSections = Array.isArray(body.sections) ? body.sections.slice(0, 3) : [];
      const sections = rawSections
        .map((s, idx) => ({
          id: String(s?.id || `sec_${idx}`),
          heading: String(s?.heading || 'Study Section').slice(0, 120),
          excerpt: cleanExcerptForAi(s?.excerpt || '', 2800),
          page_start: Number(s?.page_start) || 1,
          page_end: Number(s?.page_end) || Number(s?.page_start) || 1,
        }))
        .filter((s) => s.excerpt.length >= 30);

      if (sections.length === 0) {
        return res.status(400).json({ ok: false, error: 'Missing sections' });
      }

      const combinedSample = sections.map((s) => s.excerpt).join('\n');
      const isArabic = body.language === 'ar' || detectArabic(combinedSample);
      const { system, user } = buildBatchPrompts(sections, isArabic);
      const { data: rawOut, model } = await callLlmJson(cfg, system, user, 4096);
      const outArr = Array.isArray(rawOut)
        ? rawOut
        : Array.isArray(rawOut?.sections)
        ? rawOut.sections
        : Array.isArray(rawOut?.results)
        ? rawOut.results
        : [];

      const results = outArr
        .filter((item) => item && typeof item === 'object')
        .map((item, idx) => {
          const fallbackId = sections[idx]?.id || `sec_${idx}`;
          const cloned = { ...item, id: String(item.id || fallbackId) };
          if (Array.isArray(cloned.questions)) {
            cloned.questions = shuffleQuizQuestions(cloned.questions);
          }
          return cloned;
        });

      return res.status(200).json({
        ok: true,
        provider: cfg.provider,
        model,
        results,
      });
    }

    const heading = String(body.heading || 'Study Section').slice(0, 120);
    const excerpt = cleanExcerptForAi(body.excerpt || '', 4200);
    const pageStart = Number(body.page_start) || 1;
    const pageEnd = Number(body.page_end) || pageStart;

    if (!excerpt) {
      return res.status(400).json({ ok: false, error: 'Missing excerpt' });
    }

    const isArabic = body.language === 'ar' || detectArabic(excerpt) || detectArabic(heading);
    const { system, user } = buildSectionPrompts(heading, excerpt, pageStart, pageEnd, isArabic);
    const { data: result, model } = await callLlmJson(cfg, system, user, 2400);
    if (result && Array.isArray(result.questions)) {
      result.questions = shuffleQuizQuestions(result.questions);
    }

    return res.status(200).json({
      ok: true,
      provider: cfg.provider,
      model,
      result,
    });
  } catch (err) {
    const status = err && typeof err.httpStatus === 'number' && err.httpStatus === 429 ? 429 : 502;
    return res.status(status).json({
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
