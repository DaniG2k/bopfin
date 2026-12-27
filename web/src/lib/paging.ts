import { useCallback, useEffect, useRef, useState, type DependencyList } from "react";
import { errorMessage, isAbort } from "../api/client";
import type { Paged } from "../api/types";

interface PagedState<T> {
  items: T[];
  total: number;
  loading: boolean;
  loadingMore: boolean;
  /** The first page couldn't be loaded; `items` may still hold the previous query's results. */
  error: string | null;
  /** The last `loadMore` failed; `items` are intact and `loadMore` may be called again. */
  loadMoreError: string | null;
  /** The server returned nothing new: stop asking, whatever `total` says. */
  exhausted: boolean;
}

export interface PagedList<T> extends PagedState<T> {
  hasMore: boolean;
  loadMore: () => void;
  reload: () => void;
}

/**
 * Offset-paged list for infinite grids. Restarts from the first page whenever
 * `deps` change and keeps the previous items on screen while it does.
 */
export function usePagedList<T extends { id: string }>(
  fetchPage: (offset: number, limit: number, signal: AbortSignal) => Promise<Paged<T>>,
  deps: DependencyList,
  pageSize = 60,
): PagedList<T> {
  const [state, setState] = useState<PagedState<T>>({
    items: [],
    total: 0,
    loading: true,
    loadingMore: false,
    error: null,
    loadMoreError: null,
    exhausted: false,
  });
  const [nonce, setNonce] = useState(0);
  const stateRef = useRef(state);
  stateRef.current = state;
  const fetchRef = useRef(fetchPage);
  fetchRef.current = fetchPage;
  const generation = useRef(0);
  const controllerRef = useRef<AbortController | null>(null);

  useEffect(() => {
    const controller = new AbortController();
    controllerRef.current = controller;
    const mine = ++generation.current;
    setState((previous) => ({ ...previous, loading: true, loadingMore: false, error: null, loadMoreError: null }));
    fetchRef
      .current(0, pageSize, controller.signal)
      .then((page) => {
        if (mine !== generation.current) return;
        setState({
          items: page.items,
          total: page.total,
          loading: false,
          loadingMore: false,
          error: null,
          loadMoreError: null,
          exhausted: page.items.length === 0,
        });
      })
      .catch((cause: unknown) => {
        if (mine !== generation.current || isAbort(cause)) return;
        setState((previous) => ({ ...previous, loading: false, error: errorMessage(cause) }));
      });
    return () => controller.abort();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, pageSize, nonce]);

  const loadMore = useCallback(() => {
    const current = stateRef.current;
    const signal = controllerRef.current?.signal;
    if (!signal || current.loading || current.loadingMore || current.exhausted || current.items.length >= current.total) return;
    const mine = generation.current;
    setState((previous) => ({ ...previous, loadingMore: true, loadMoreError: null }));
    fetchRef
      .current(current.items.length, pageSize, signal)
      .then((page) => {
        if (mine !== generation.current) return;
        setState((previous) => {
          // Guards against overlap when the underlying order shifts between pages (e.g. random sort).
          const seen = new Set(previous.items.map((item) => item.id));
          const fresh = page.items.filter((item) => !seen.has(item.id));
          return {
            ...previous,
            items: [...previous.items, ...fresh],
            total: page.total,
            loadingMore: false,
            exhausted: fresh.length === 0,
          };
        });
      })
      .catch((cause: unknown) => {
        if (mine !== generation.current || isAbort(cause)) return;
        setState((previous) => ({ ...previous, loadingMore: false, loadMoreError: errorMessage(cause) }));
      });
  }, [pageSize]);

  const reload = useCallback(() => setNonce((value) => value + 1), []);

  return {
    ...state,
    hasMore: !state.exhausted && state.items.length < state.total,
    loadMore,
    reload,
  };
}
