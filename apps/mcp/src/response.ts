export const CHARACTER_LIMIT = 25_000;

type ResponseFormat = 'json' | 'markdown';

type PaginatedResponse = Record<string, unknown> & {
  total: number;
  count: number;
  offset: number;
  items: unknown[];
  hasMore: boolean;
};

function render(value: Record<string, unknown>, format: ResponseFormat): string {
  const json = JSON.stringify(value, null, 2);
  return format === 'json' ? json : `# SecretHub\n\n\`\`\`json\n${json}\n\`\`\``;
}

function isPaginatedResponse(value: Record<string, unknown>): value is PaginatedResponse {
  return Array.isArray(value.items)
    && typeof value.total === 'number'
    && typeof value.count === 'number'
    && typeof value.offset === 'number'
    && typeof value.hasMore === 'boolean';
}

function pageWithItemCount(value: PaginatedResponse, itemCount: number): PaginatedResponse {
  const items = value.items.slice(0, itemCount);
  const hasMore = value.offset + items.length < value.total;
  const { nextOffset: ignoredNextOffset, ...metadata } = value;
  return {
    ...metadata,
    count: items.length,
    items,
    hasMore,
    ...(hasMore ? { nextOffset: value.offset + items.length } : {}),
  };
}

export function createToolResponse(value: Record<string, unknown>, format: ResponseFormat, characterLimit = CHARACTER_LIMIT) {
  let response = value;
  let text = render(response, format);

  if (text.length > characterLimit && isPaginatedResponse(response) && response.items.length > 1) {
    let lower = 1;
    let upper = response.items.length - 1;
    let bestCount = 1;

    while (lower <= upper) {
      const itemCount = Math.floor((lower + upper) / 2);
      const candidate = pageWithItemCount(response, itemCount);
      if (render(candidate, format).length <= characterLimit) {
        bestCount = itemCount;
        lower = itemCount + 1;
      } else {
        upper = itemCount - 1;
      }
    }

    response = pageWithItemCount(response, bestCount);
    text = render(response, format);
  }

  return { content: [{ type: 'text' as const, text }], structuredContent: response };
}
