export function terminalDocument(document: Document): Document {
  const nonce = document.querySelector<HTMLMetaElement>('meta[name="tsukimi-style-nonce"]')?.nonce;
  if (!nonce || !/^[A-Za-z0-9+/_-]{16,}={0,2}$/.test(nonce)) return document;
  return new Proxy(document, {
    get(target, property) {
      if (property === "createElement") {
        return (tag: string, options?: ElementCreationOptions) => {
          const element = target.createElement(tag, options);
          if (element instanceof HTMLStyleElement) element.nonce = nonce;
          return element;
        };
      }
      const value: unknown = Reflect.get(target, property, target);
      return typeof value === "function" ? value.bind(target) : value;
    },
  });
}
