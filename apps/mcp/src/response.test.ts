import { createToolResponse } from './response.js';

describe('createToolResponse', () => {
  it('shrinks paginated results by whole items and updates pagination fields', () => {
    const original = {
      total: 12,
      count: 5,
      offset: 4,
      items: ['alpha', 'bravo', 'charlie', 'delta', 'echo'],
      hasMore: true,
      nextOffset: 9,
    };

    const response = createToolResponse(original, 'json', 100);
    const structured = response.structuredContent;

    expect(structured.items).toEqual(['alpha']);
    expect(structured).toMatchObject({ total: 12, count: 1, offset: 4, hasMore: true, nextOffset: 5 });
    expect(JSON.parse(response.content[0].text)).toEqual(structured);
  });

  it('keeps a single oversized page item complete', () => {
    const item = { id: 'large', detail: 'x'.repeat(200) };
    const value = { total: 1, count: 1, offset: 0, items: [item], hasMore: false };
    const response = createToolResponse(value, 'json', 80);

    expect(response.structuredContent).toEqual(value);
    expect(JSON.parse(response.content[0].text)).toEqual(value);
    expect(response.content[0].text.length).toBeGreaterThan(80);
  });

  it('selects the largest complete prefix that fits and preserves the cursor', () => {
    const value = {
      total: 8,
      count: 6,
      offset: 2,
      items: ['a'.repeat(40), 'b'.repeat(40), 'c'.repeat(40), 'd'.repeat(40), 'e'.repeat(40), 'f'.repeat(40)],
      hasMore: false,
    };
    const budget = JSON.stringify({ ...value, count: 2, items: value.items.slice(0, 2), hasMore: true, nextOffset: 4 }, null, 2).length;
    const oneItem = createToolResponse(value, 'json', budget - 1);
    const twoItems = createToolResponse(value, 'json', budget);

    expect(oneItem.structuredContent.items).toEqual(value.items.slice(0, 1));
    expect(twoItems.structuredContent.items).toEqual(value.items.slice(0, 2));
    expect(twoItems.structuredContent).toMatchObject({ count: 2, offset: 2, hasMore: true, nextOffset: 4 });
    expect(JSON.parse(twoItems.content[0].text)).toEqual(twoItems.structuredContent);
    expect(twoItems.content[0].text.length).toBe(budget);
  });

  it('keeps oversized non-paginated replies complete in Markdown', () => {
    const value = { item: { id: 'single', detail: 'x'.repeat(200) }, notice: 'complete' };
    const response = createToolResponse(value, 'markdown', 80);

    expect(response.structuredContent).toEqual(value);
    expect(response.content[0].text).toContain(JSON.stringify(value, null, 2));
    expect(response.content[0].text.length).toBeGreaterThan(80);
  });
});
