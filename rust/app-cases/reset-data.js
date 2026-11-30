'use strict';

// Repõe o banco local no estado fixo antes de cada caso do app record/replay.
const fs = require('fs');
const path = require('path');

const target = process.env.FABLAB_DATA_DIR;
if (!target) throw new Error('defina FABLAB_DATA_DIR');
fs.mkdirSync(target, { recursive: true });
fs.copyFileSync(path.join(__dirname, 'fixtures', 'db.json'), path.join(target, 'db.json'));
