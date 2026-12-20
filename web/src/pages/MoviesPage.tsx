import { useState } from "react";
import { Clapperboard } from "lucide-react";
import { api } from "../api/client";
import type { MovieSort } from "../api/types";
import { useDebounced } from "../lib/hooks";
import { usePagedList } from "../lib/paging";
import { useAuth } from "../context/AuthContext";
import { BrowseGrid, useGenreMemory } from "../components/BrowseGrid";
import { SearchField, SelectField } from "../components/ui";

const SORTS: { id: MovieSort; label: string }[] = [
  { id: "added", label: "Recently added" },
  { id: "title", label: "Title A–Z" },
  { id: "year", label: "Release year" },
  { id: "rating", label: "Top rated" },
  { id: "random", label: "Surprise me" },
];

export function MoviesPage() {
  const { libraryRevision } = useAuth();
  const [search, setSearch] = useState("");
  const [genre, setGenre] = useState("");
  const [sort, setSort] = useState<MovieSort>("added");
  const [yearText, setYearText] = useState("");
  const q = useDebounced(search.trim(), 250);
  const year = /^(18|19|20|21)\d{2}$/.test(yearText) ? Number(yearText) : null;

  const list = usePagedList(
    (offset, limit, signal) => api.movies({ q, genre, year, sort, limit, offset }, signal),
    [q, genre, year, sort, libraryRevision],
  );
  const genres = useGenreMemory("movies", list.items);

  return (
    <BrowseGrid
      title="Movies"
      noun="movie"
      icon={Clapperboard}
      list={list}
      genres={genres}
      genre={genre}
      onGenre={setGenre}
      filtered={q !== "" || genre !== "" || year !== null}
      emptyHint="Add a Movies library in Settings and Bopfin will scan it — .mkv, .mp4, .avi and .ogm files are all welcome."
      toolbar={
        <>
          <SearchField value={search} onChange={setSearch} placeholder="Search movies" className="min-w-0 flex-1 sm:w-64 sm:flex-none" />
          <input
            className="field w-24 rounded-full text-center"
            value={yearText}
            onChange={(event) => setYearText(event.target.value.replace(/\D/g, "").slice(0, 4))}
            placeholder="Year"
            inputMode="numeric"
            aria-label="Filter by release year"
          />
          <SelectField value={sort} options={SORTS} onChange={setSort} label="Sort movies" className="w-44" />
        </>
      }
    />
  );
}
