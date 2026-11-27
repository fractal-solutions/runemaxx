/** Run the agent with the offline mock LLM adapter (Windows-friendly script). */
Bun.env.QFLOW_MOCK = '1';
await import('./main.ts');
