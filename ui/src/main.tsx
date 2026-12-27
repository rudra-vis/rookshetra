import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './app/App';
import { createClient } from './app/createClient';
import { quietRightClick } from './app/rightClick';
import './styles.css';

const client = await createClient(window.location.search);
const root = document.getElementById('root');
if (root) {
  quietRightClick(document);
  createRoot(root).render(
    <StrictMode>
      <App client={client} />
    </StrictMode>,
  );
}
