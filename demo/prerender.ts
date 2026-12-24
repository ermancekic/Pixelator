import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Plugin } from 'vite';
import { ARTISTS, packFacts, packRecordings } from './pack';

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

/** Questions the rest of the page leaves open. The page shows them and the structured data repeats them. */
export const FAQ: [question: string, answer: string][] = [
  ['Is it an image generator?', 'No. The agent draws with tools, looks at the result and corrects it.'],
  ['Do I need an account or API key?', 'No, and no Aseprite either.'],
  ['What can it export?', 'PNG, GIF, sprite sheets with Aseprite JSON, tilesets for Tiled, Godot and Unity, palettes.'],
  ['Must the editor be open?', 'No. With "pixelator stdio" the agent draws without it.'],
];

/** What each of the seven agents drew; the tabs start with the houses and end with the ground. */
const ARTIST_NAMES: [artist: number, name: string][] = [
  [2, 'Homes and shops'],
  [3, 'Town and traffic'],
  [4, 'Harbor and ships'],
  [5, 'Station and mountain'],
  [6, 'People'],
  [7, 'Animals'],
  [1, 'Ground and nature'],
];
const tab = ([artist, name]: (typeof ARTIST_NAMES)[number], index: number) =>
  `<button type="button" role="tab" id="tab-${ARTISTS[artist - 1]}" aria-selected="${!index}" aria-controls="pack-sheet" data-artist="${artist}" data-t="artist${artist}">${name}</button>`;

/** The version the release check compares with the tag. */
const VERSION = /^version = "(.+)"$/m.exec(readFileSync(new URL('../Cargo.toml', import.meta.url), 'utf8'))![1];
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
      softwareVersion: VERSION,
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
        const facts = packFacts(packRecordings());
        const parts: Record<string, string> = {
          'pack-assets': facts.assets.toLocaleString('en-US'),
          'pack-frames': facts.frames.toLocaleString('en-US'),
          'pack-tabs': ARTIST_NAMES.map(tab).join(''),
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
