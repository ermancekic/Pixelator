import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Plugin } from 'vite';

/** One row of docs/horse-benchmark-results.md. */
export interface HorseRun {
  vendor: string;
  model: string;
  client: string;
  effort: string;
  time: string;
  minutes: number;
  cost: string;
  dollars: number;
  batches: string;
  reviews: string;
  notes: string;
}

const doc = (name: string) => readFileSync(new URL(`../docs/${name}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const escape = (text: string) =>
  text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** Reads the result tables, so a run added to the document appears on the page with the next build. */
export function horseRuns(markdown: string): HorseRun[] {
  return markdown
    .split(/^## /m)
    .slice(1)
    .flatMap(section => {
      const lines = section.split('\n');
      const vendor = lines[0].trim();
      const head = lines.findIndex(line => line.startsWith('| Model |'));
      if (head < 0) return [];
      const end = lines.findIndex((line, index) => index > head && !line.startsWith('|'));
      return lines.slice(head + 2, end < 0 ? undefined : end).map(line => {
        const [model, client, effort, time, cost, batches, reviews, notes] = line
          .split('|')
          .slice(1, -1)
          .map(cell => cell.trim());
        return {
          vendor,
          model,
          client,
          effort,
          time,
          minutes: parseFloat(time),
          cost,
          dollars: parseFloat(cost.replace('$', '')),
          batches,
          reviews,
          notes,
        };
      });
    });
}

/** The prompt every model got. */
export const horsePrompt = (markdown: string) => /```text\n([\s\S]*?)\n```/.exec(markdown)![1];

/** Questions people and agents ask before they pick a tool. The page shows them and the structured data repeats them. */
export const FAQ: [question: string, answer: string][] = [
  [
    'What is Pixelator?',
    'Pixelator is an open-source pixel art editor with a built-in MCP server. AI agents and people draw in the same projects: sprites, tilesets, animations and backgrounds.',
  ],
  [
    'Which AI agents can use it?',
    'Any client that speaks the Model Context Protocol over HTTP or stdio. There are setup guides for Claude Code, Codex and Antigravity.',
  ],
  [
    'Is it an image generator?',
    'No. Pixelator contains no image model. The agent places pixels with drawing operations such as rows, shapes, curves, fills and gradients, looks at the result and corrects it. Every step is a revision you can restore.',
  ],
  [
    'Do I need Aseprite, an account or an API key?',
    'No. Pixelator is an editor of its own, runs on your computer and is free under the MIT license with attribution. You only need an AI agent if you want one to draw.',
  ],
  [
    'What can it export?',
    'PNG, animated GIF, sprite sheets with Aseprite-compatible JSON, tilesets for Tiled, Godot and Unity, and palettes as GPL, PAL or HEX.',
  ],
  [
    'Does an agent need the editor open?',
    'No. Started with "stdio", Pixelator works headless: the agent draws without the editor, an open port or Node.js, and you can open the result in the editor later.',
  ],
  [
    'How do I install Pixelator?',
    'Download the release for Windows, macOS or Linux from GitHub, unpack it and run "pixelator". You need Rust and Node.js only to build it yourself.',
  ],
];

const SITE = 'https://ermancekic.github.io/Pixelator/';
const REPOSITORY = 'https://github.com/ermancekic/Pixelator';

function structuredData(runs: HorseRun[]): string {
  const graph = [
    {
      '@type': 'SoftwareApplication',
      name: 'Pixelator',
      url: SITE,
      sameAs: REPOSITORY,
      applicationCategory: 'DesignApplication',
      operatingSystem: 'Windows, macOS, Linux',
      description:
        'Open-source pixel art editor with a built-in MCP server. AI agents such as Claude Code, Codex and Antigravity draw sprites, tilesets and animations with it.',
      softwareHelp: `${REPOSITORY}/blob/main/docs/mcp.md`,
      downloadUrl: `${REPOSITORY}/releases/latest`,
      softwareVersion: '0.1.0',
      license: `${REPOSITORY}/blob/main/LICENSE`,
      isAccessibleForFree: true,
      offers: { '@type': 'Offer', price: 0, priceCurrency: 'USD' },
      screenshot: `${SITE}preview.png`,
      keywords:
        'pixel art editor, MCP server, Model Context Protocol, AI agents, sprite editor, tileset editor, sprite animation, game assets',
      featureList: [
        'MCP server over HTTP and stdio',
        'Layers, frames, tags and onion skin',
        'Tilesets with autotiles, collision and terrain',
        'Export to PNG, GIF, sprite sheet, Aseprite JSON, Tiled, Godot and Unity',
        'Revision history',
      ],
    },
    {
      '@type': 'FAQPage',
      mainEntity: FAQ.map(([name, text]) => ({
        '@type': 'Question',
        name,
        acceptedAnswer: { '@type': 'Answer', text },
      })),
    },
    {
      '@type': 'Dataset',
      name: 'Horse Benchmark: LLM pixel art over MCP',
      url: `${SITE}#horses`,
      license: `${REPOSITORY}/blob/main/LICENSE`,
      isAccessibleForFree: true,
      description: `${runs.length} language models from ${[...new Set(runs.map(run => run.vendor))].join(', ')} get the same prompt and each draw a 300×300 pixel art horse with Pixelator's drawing tools. With picture, time, API cost, batches and reviews per run.`,
      distribution: {
        '@type': 'DataDownload',
        encodingFormat: 'text/markdown',
        contentUrl: 'https://raw.githubusercontent.com/ermancekic/Pixelator/main/docs/horse-benchmark-results.md',
      },
    },
  ];
  return `<script type="application/ld+json">${JSON.stringify({ '@context': 'https://schema.org', '@graph': graph })}</script>`;
}

const card = (run: HorseRun) =>
  `<li class="horse" data-vendor="${escape(run.vendor)}" data-minutes="${run.minutes}" data-dollars="${run.dollars}"><button type="button"><img src="../docs/assets/horse-benchmark/${run.model}.png" width="300" height="300" loading="lazy" alt="Pixel art horse drawn by ${escape(run.model)}" /><strong>${escape(run.model)}</strong><span class="cost">${escape(run.cost)}</span><span class="time">${run.minutes} min</span></button></li>`;
const row = (run: HorseRun) =>
  `<tr>${[run.model, run.vendor, run.client, run.effort, run.time, run.cost, run.batches, run.reviews, run.notes].map(cell => `<td>${escape(cell)}</td>`).join('')}</tr>`;

/** Writes everything that search engines and agents should read into the HTML itself; scripts only add interaction. */
export function prerender(): Plugin {
  return {
    name: 'prerender',
    transformIndexHtml: {
      order: 'pre',
      handler(html, { server }) {
        const runs = horseRuns(doc('horse-benchmark-results.md'));
        const parts: Record<string, string> = {
          'structured-data': structuredData(runs),
          'horse-count': String(runs.length),
          'horse-first': escape(runs[0].model),
          'horse-cards': runs.map(card).join('\n            '),
          'horse-rows': runs.map(row).join('\n                '),
          'horse-prompt': escape(horsePrompt(doc('horse-benchmark.md'))),
          'horse-vendors': [...new Set(runs.map(run => run.vendor))]
            .map(
              vendor =>
                `<button type="button" data-vendor="${escape(vendor)}" aria-pressed="false">${escape(vendor)}</button>`,
            )
            .join(''),
          faq: FAQ.map(
            ([question, answer], index) =>
              `<details><summary data-t="faq${index + 1}q">${escape(question)}</summary><p data-t="faq${index + 1}a">${escape(answer)}</p></details>`,
          ).join('\n          '),
        };
        const page = html.replace(
          /<!--([\w-]+)-->|%([\w-]+)%/g,
          (match, comment: string, inline: string) => parts[comment ?? inline] ?? match,
        );
        // The build bundles the pictures; the development server hands them out from their folder outside the demo.
        return server
          ? page.replaceAll(
              'src="../docs/',
              `src="/@fs/${fileURLToPath(new URL('../docs/', import.meta.url)).replaceAll('\\', '/')}`,
            )
          : page;
      },
    },
  };
}
