/* Gera os PNGs do app a partir de public/img/logo.svg.
   Sem dependências: o próprio Chrome, em modo headless, desenha
   tools/icon.html do tamanho pedido e salva o print.

   Uso: node tools/make-icons.mjs
   O caminho do Chrome pode vir de CHROME, se não estiver no padrão. */
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const chrome =
  process.env.CHROME || 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe';

// lado, folga em volta da arte (fração do lado), fundo e nome do arquivo
const icons = [
  { file: 'icon-192.png', size: 192, pad: 0.08, bg: null },
  { file: 'icon-512.png', size: 512, pad: 0.08, bg: null },
  { file: 'icon-maskable-192.png', size: 192, pad: 0.2, bg: 'ffffff' },
  { file: 'icon-maskable-512.png', size: 512, pad: 0.2, bg: 'ffffff' },
  { file: 'apple-touch-icon.png', size: 180, pad: 0.08, bg: 'ffffff' },
  { file: 'favicon-32.png', size: 32, pad: 0.04, bg: null }
];

const page = pathToFileURL(path.join(root, 'tools/icon.html')).href;
const outDir = path.join(root, 'public/img');

for (const { file, size, pad, bg } of icons) {
  const target = path.join(outDir, file);
  const hash = `#s=${size}&pad=${pad}${bg ? `&bg=${bg}` : ''}`;

  execFileSync(
    chrome,
    [
      '--headless=new',
      '--disable-gpu',
      '--hide-scrollbars',
      '--force-device-scale-factor=1',
      '--default-background-color=00000000',
      `--window-size=${size},${size}`,
      `--screenshot=${target}`,
      page + hash
    ],
    { stdio: 'pipe' }
  );

  if (!fs.existsSync(target)) throw new Error(`não gerou ${file}`);
  console.log('ok', file, fs.statSync(target).size + 'b');
}
