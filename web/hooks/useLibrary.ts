import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../api';
import type { Asset, PixelStyle, Project, ProjectStyle } from '../core/types';
import { t } from '../i18n';
import type { Activity } from './useActivity';
import { useLiveState } from './useLiveState';
import type { Messages } from './useMessages';

export type Library = ReturnType<typeof useLibrary>;

/** The projects, the chosen one and its assets as far as the filter shows them. */
export function useLibrary({ run, isOccupied }: Activity, { setError, flash }: Messages) {
  const [projects, setProjects] = useState<Project[]>([]);
  const [projectId, setProjectId, projectNow] = useLiveState('');
  const [presets, setPresets] = useState<Record<PixelStyle, ProjectStyle> | null>(null);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [filter, setFilter, filterNow] = useLiveState({ search: '', type: '' });
  const listRequest = useRef(0);
  const project = projects.find(item => item.id === projectId);

  useEffect(() => {
    let cancelled = false;
    Promise.all([api<Project[]>('/projects'), api<Record<PixelStyle, ProjectStyle>>('/presets')])
      .then(([list, styles]) => {
        if (cancelled) return;
        const requested = new URLSearchParams(window.location.search).get('project');
        setProjects(list);
        setPresets(styles);
        setProjectId(list.find(item => item.id === requested)?.id ?? list[0]?.id ?? '');
      })
      .catch(e => setError(e.message));
    return () => {
      cancelled = true;
    };
  }, []);

  /** Only the answer to the last request counts, and only while its project is still chosen. */
  const loadAssets = useCallback(async () => {
    const serial = ++listRequest.current;
    const id = projectNow.current;
    const { search, type } = filterNow.current;
    if (!id) {
      setAssets([]);
      return;
    }
    const relevant = () => serial === listRequest.current && id === projectNow.current;
    try {
      const next = await api<Asset[]>(
        `/assets?projectId=${encodeURIComponent(id)}&q=${encodeURIComponent(search)}&type=${type}`,
      );
      if (relevant()) setAssets(next);
    } catch (e) {
      if (relevant()) setError((e as Error).message);
    }
  }, []);
  useEffect(() => {
    void loadAssets();
  }, [projectId, filter.search, filter.type]);
  useEffect(() => setAssets([]), [projectId]);

  /** Empties the list and drops the answer of a request that still runs. */
  const clearAssets = () => {
    ++listRequest.current;
    setAssets([]);
  };
  const forgetAsset = (id: string) => {
    setAssets(list => list.filter(item => item.id !== id));
    void loadAssets();
  };
  const reloadProjects = () =>
    api<Project[]>('/projects')
      .then(list => {
        setProjects(list);
        if (!list.some(item => item.id === projectNow.current)) setProjectId(list[0]?.id ?? '');
      })
      .catch(() => {
        /* The list stays as it is; the next event asks again. */
      });

  const show = (next: Project) => {
    setProjects(list => [...list.filter(item => item.id !== next.id), next]);
    setProjectId(next.id);
  };
  const createProject = async (name: string, preset: PixelStyle) => {
    if (isOccupied()) return;
    return run(async () => {
      show(await api<Project>('/projects', { name, preset }));
      return true;
    });
  };
  const importProject = async (file: File) => {
    if (isOccupied()) return;
    await run(async () => {
      show(await api<Project>('/projects/import', new Blob(['{"project":', file, '}'])));
      flash(t('Projekt importiert'));
    });
  };
  const deleteProject = async () => {
    if (!project || isOccupied()) return;
    return run(async () => {
      await api(`/projects/${project.id}`, undefined, 'DELETE');
      clearAssets();
      setProjects(list => list.filter(item => item.id !== project.id));
      setProjectId(projects.find(item => item.id !== project.id)?.id ?? '');
      flash(t('Projekt gelöscht'));
      return true;
    });
  };
  const updateStyle = (style: ProjectStyle) =>
    run(
      async () => {
        const next = await api<Project>(`/projects/${projectId}`, { style }, 'PATCH');
        setProjects(list => list.map(item => (item.id === next.id ? next : item)));
        flash(t('Projektstil gespeichert · gilt für neue Assets'));
      },
      { keepError: true },
    );

  return {
    projects,
    project,
    projectId,
    selectProject: setProjectId,
    isCurrentProject: (id: string | undefined) => id === projectNow.current,
    presets,
    assets,
    filter,
    setFilter,
    loadAssets,
    clearAssets,
    forgetAsset,
    reloadProjects,
    createProject,
    importProject,
    deleteProject,
    updateStyle,
  };
}
