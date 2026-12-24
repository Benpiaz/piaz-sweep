'use strict';
// A made-up computer for the demo page: sizes in GB, ages in days. No real person's files.
// d(name, age, children) is a folder, f(name, size, age) a file, and a number stands for many small files.
const d = (name, age, ...kids) => ({ name, age, kids });
const f = (name, size, age) => ({ name, size, age, file: true });

const SAMPLE = d('C:\\', 0,
  d('Users', 0,
    d('alex', 0,
      d('AppData', 0,
        d('Local', 0,
          d('Google', 0, d('Chrome', 0, d('User Data', 0, d('Default', 0, d('Cache', 0, 3.9), d('Code Cache', 0, 1.2), 4.1)))),
          d('Temp', 0, d('installer-7f31', 40, 2.4), d('render-preview', 12, 5.7), d('update-cache', 3, 1.6)),
          d('npm-cache', 2, 6.8), d('pip', 9, d('cache', 9, 4.3)), d('ms-playwright', 30, 2.9),
          d('Packages', 1, 7.4),
          d('Docker', 5, d('wsl', 5, f('ext4.vhdx', 28.2, 5))),
          d('Programs', 14, d('Editor', 14, 2.2), d('Notes', 60, 0.9))),
        d('Roaming', 0, d('Code', 0, d('CachedData', 1, 1.1), 1.8), d('Slack', 0, d('Cache', 0, 1.5), 0.6))),
      d('.cache', 20, d('huggingface', 20, d('hub', 20, d('models--example--llm-8b', 210, 16.1), d('models--example--whisper', 95, 3.1), d('models--example--sdxl', 330, 6.9)))),
      d('.cargo', 4, d('registry', 4, 3.7)),
      d('Projects', 0,
        d('web-shop', 1, d('node_modules', 1, 1.6), d('.next', 1, 2.3), 0.7),
        d('render-engine', 45, d('target', 45, 21.4), 0.6),
        d('old-prototype', 420, d('node_modules', 420, 1.9), d('assets', 420, 4.8), 0.3),
        d('ml-notebooks', 130, d('.venv', 130, 7.2), d('datasets', 130, 12.5))),
      d('Videos', 3,
        d('Holiday 2024', 480, f('beach-4k.mov', 18.6, 480), f('sunset-4k.mov', 12.2, 480), 6.1),
        d('Screen recordings', 75, f('workshop.mkv', 9.8, 75), f('demo-final.mkv', 5.4, 130), 3.2), f('interview.mp4', 7.7, 200)),
      d('Downloads', 0, f('linux-desktop.iso', 5.8, 260), f('game-setup.exe', 11.3, 190), f('photos-backup.zip', 14.9, 340), 3.8),
      d('Pictures', 6, d('Camera', 6, 22.7), d('Raw', 400, 21.5)),
      d('Documents', 0, 8.4), d('Music', 700, 13.6))),
  d('Windows', 0, d('WinSxS', 4, 9.8), d('System32', 1, 8.6), d('SoftwareDistribution', 6, d('Download', 6, 4.7)), d('Installer', 90, 3.4), 6.2),
  d('Program Files', 2, d('Video Editor', 30, 6.3), d('Office', 11, 4.4), d('Photo Studio', 160, 5.2), 7.7),
  d('Program Files (x86)', 9, d('Games', 9, d('Space Trader', 380, 26.8), d('City Builder', 25, 28.1)), 5.1),
  d('ProgramData', 1, d('Package Cache', 50, 4.6), 3.9),
  f('pagefile.sys', 16, 0), f('hiberfil.sys', 12.7, 0));

if (typeof module !== 'undefined') module.exports = { SAMPLE };
