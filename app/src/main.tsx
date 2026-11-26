import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
// Bundled fonts (plan DS-3): the same DM Sans / DM Serif Display as astrodai.com, offline.
import '@fontsource/dm-sans/400.css';
import '@fontsource/dm-sans/500.css';
import '@fontsource/dm-sans/600.css';
import '@fontsource/dm-sans/700.css';
import '@fontsource/dm-serif-display/400.css';
import App from './App';
import './styles.css';

createRoot(document.getElementById('root')!).render(<StrictMode><App /></StrictMode>);
