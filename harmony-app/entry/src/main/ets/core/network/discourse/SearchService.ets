// @contract
// Owned state:    tagPermissions, tagSearchCache, fullSearchCache (cleared on account switch)
// Inputs/Events:  searchTopics, searchFullSite, searchMentionUsers, canCreateTag, searchTags, searchDirectoryUsers, clearCaches
// Forbidden:      UI imports, DiscourseClient direct import
// Log tag:        [harmony.discourse.search]
// Targeted test:  node scripts/test-harmony-regressions.cjs

import {
  asArray,
  asRecord,
  CategoryMeta,
  readBool,
  readNonEmptyStr,
  readNum,
  readStr,
  SearchHitItem,
  SearchTagItem,
  TopicSummary,
  TopicUser
} from '../../model/LinuxDoModels';
import { ArkWebApiBridge } from '../ArkWebApiBridge';
import { DiscourseCallResult } from '../LindoDiscourseClient';
import { AvatarCache } from './AvatarCache';
import { ApiResult, GlobalSearchBundle, SearchCache, TagChoices } from './DiscourseClientModels';
import { DiscourseMappers } from './DiscourseMappers';

export class SearchService {
  static readonly tagPermissions = new SearchCache<boolean>();
  static readonly tagSearchCache = new SearchCache<TagChoices>();
  static readonly fullSearchCache = new SearchCache<GlobalSearchBundle>();

  static clearCaches(): void {
    SearchService.tagPermissions.clear();
    SearchService.tagSearchCache.clear();
    SearchService.fullSearchCache.clear();
  }

  static async searchTopics(
    query: string,
    categoryCache: Map<number, CategoryMeta>,
    callDiscourse: (op: string, params: Record<string, Object>) => Promise<DiscourseCallResult>
  ): Promise<ApiResult<TopicSummary[]>> {
    const trimmed: string = query.trim();
    if (trimmed.length === 0) {
      return new ApiResult<TopicSummary[]>(true, [], 200);
    }
    const params: Record<string, Object> = {};
    params['query'] = trimmed;
    params['page'] = 1;
    params['omitPageOne'] = true;
    params['background'] = true;
    params['includeInlineUsers'] = false;
    const res: DiscourseCallResult = await callDiscourse('search_community', params);
    if (!res.ok) {
      return DiscourseMappers.discourseFailureToApiResult<TopicSummary[]>(res, '搜索话题失败');
    }
    const root: Record<string, Object> | null = asRecord(res.data);
    const rawTopics: Object[] = asArray(root !== null ? root['topics'] : null);
    const items: TopicSummary[] = [];
    for (let i = 0; i < rawTopics.length; i++) {
      const tRec: Record<string, Object> | null = asRecord(rawTopics[i]);
      if (tRec !== null) {
        items.push(DiscourseMappers.mapDiscourseTopicSummary(tRec, categoryCache));
      }
    }
    return new ApiResult<TopicSummary[]>(true, items, res.status);
  }

  static async searchFullSite(
    query: string,
    page: number,
    callDiscourse: (op: string, params: Record<string, Object>) => Promise<DiscourseCallResult>
  ): Promise<ApiResult<GlobalSearchBundle>> {
    const trimmed: string = query.trim();
    if (trimmed.length === 0) {
      return new ApiResult<GlobalSearchBundle>(true, new GlobalSearchBundle(), 200);
    }
    const gen: number = ArkWebApiBridge.shared().getSessionGen();
    const key: string = gen.toString() + '|search|' + trimmed + '|' + page.toString();
    const cached = SearchService.fullSearchCache.get(key);
    if (cached) {
      return new ApiResult<GlobalSearchBundle>(true, cached, 200);
    }
    const params: Record<string, Object> = {};
    params['query'] = trimmed;
    params['page'] = Math.max(1, page);
    params['omitPageOne'] = true;
    // 严格携带 Discourse-Background: true，绝不触发前台自动弹盾或连坐全站；
    // 若命中 CF 质询则向 UI 透传 challengeRequired=true，由用户主动点击「去验证」按钮后再续搜。
    params['background'] = true;
    params['includeInlineUsers'] = page === 1;
    params['inlineUserLimit'] = 6;
    params['inlineUserMaxLen'] = 32;
    const res: DiscourseCallResult = await callDiscourse('search_community', params);
    if (!res.ok) {
      if (res.isChallenge) {
        return new ApiResult<GlobalSearchBundle>(
          false,
          null,
          res.status,
          '需要完成站点安全验证后继续搜索',
          true,
          false
        );
      }
      if (res.status === 401 || res.status === 403) {
        const needsLogin: boolean = res.isUnauthenticated || res.status === 401;
        const serverMsg: string = res.errorMessageZh.trim();
        const deniedMsg: string = (serverMsg.length > 0 && !serverMsg.startsWith('请求失败'))
          ? serverMsg
          : '当前账号暂无权限查看此搜索结果';
        return new ApiResult<GlobalSearchBundle>(
          false,
          null,
          res.status,
          needsLogin ? '登录后查看完整搜索结果' : deniedMsg,
          false,
          needsLogin
        );
      }
      return new ApiResult<GlobalSearchBundle>(
        false,
        null,
        res.status,
        res.errorMessageZh.length > 0 ? res.errorMessageZh : '搜索暂不可用，请稍后重试',
        false,
        false
      );
    }
    const root: Record<string, Object> | null = asRecord(res.data);
    if (root === null) {
      return new ApiResult<GlobalSearchBundle>(false, null, res.status, '响应格式异常，请稍后重试');
    }
    const bundle: GlobalSearchBundle = new GlobalSearchBundle();

    const rawUsers: Object[] = asArray(root['users']);
    for (let i = 0; i < rawUsers.length; i++) {
      const uRec: Record<string, Object> | null = asRecord(rawUsers[i]);
      if (uRec !== null) {
        const u: TopicUser = DiscourseMappers.mapDiscourseTopicUser(uRec);
        if (u.username.trim().length > 0) {
          if (u.avatarTemplate.length > 0) {
            AvatarCache.cache(u.username, u.avatarTemplate);
          }
          bundle.users.push(u);
        }
      }
    }

    const rawTags: Object[] = asArray(root['tags']);
    for (let i = 0; i < rawTags.length; i++) {
      const tObj: Record<string, Object> | null = asRecord(rawTags[i]);
      const nm: string = readStr(tObj, 'name', '').trim();
      const cnt: number = readNum(tObj, 'topicCount', 0);
      if (nm.length > 0) {
        bundle.tags.push(nm);
        bundle.tagItems.push(new SearchTagItem(nm, cnt));
      }
    }

    const rawPosts: Object[] = asArray(root['posts']);
    for (let i = 0; i < rawPosts.length; i++) {
      const pRec: Record<string, Object> | null = asRecord(rawPosts[i]);
      if (pRec === null) {
        continue;
      }
      const hit: SearchHitItem = new SearchHitItem();
      hit.topicId = readNum(pRec, 'topicId', 0);
      hit.postNumber = readNum(pRec, 'postNumber', 1);
      hit.title = readStr(pRec, 'title', '');
      hit.blurb = readStr(pRec, 'blurb', '');
      hit.username = readStr(pRec, 'username', '');
      hit.avatarTemplate = readStr(pRec, 'avatarTemplate', '');
      hit.categoryId = readNum(pRec, 'categoryId', 0);
      hit.likeCount = readNum(pRec, 'likeCount', 0);
      hit.postsCount = readNum(pRec, 'postsCount', 1);
      hit.createdAtIso = readStr(pRec, 'createdAt', '');
      hit.visited = readBool(pRec, 'visited', false);
      if (hit.topicId > 0) {
        bundle.hits.push(hit);
      }
    }

    bundle.hasMorePosts = readBool(root, 'hasMore', false);
    if (gen === ArkWebApiBridge.shared().getSessionGen()) {
      SearchService.fullSearchCache.put(key, bundle, 30000);
    }
    return new ApiResult<GlobalSearchBundle>(true, bundle, res.status);
  }

  static async searchMentionUsers(
    term: string,
    callDiscourse: (op: string, params: Record<string, Object>) => Promise<DiscourseCallResult>
  ): Promise<TopicUser[]> {
    const params: Record<string, Object> = {};
    params['term'] = term;
    params['limit'] = 8;
    params['background'] = true;
    const res: DiscourseCallResult = await callDiscourse('search_mention_users', params);
    if (!res.ok) {
      return [];
    }
    const root: Record<string, Object> | null = asRecord(res.data);
    const raw: Object[] = asArray(root !== null ? root['users'] : null);
    const out: TopicUser[] = [];
    for (let i = 0; i < raw.length; i++) {
      const rec: Record<string, Object> | null = asRecord(raw[i]);
      if (rec !== null) {
        out.push(DiscourseMappers.mapDiscourseTopicUser(rec));
      }
    }
    return out;
  }

  static async canCreateTag(
    callDiscourse: (op: string, params: Record<string, Object>) => Promise<DiscourseCallResult>
  ): Promise<boolean> {
    const gen = ArkWebApiBridge.shared().getSessionGen();
    const key = gen.toString();
    const cached = SearchService.tagPermissions.get(key);
    if (cached !== undefined) {
      return cached;
    }
    const params: Record<string, Object> = {};
    params['background'] = true;
    params['fallbackCategoriesJson'] = false;
    const res: DiscourseCallResult = await callDiscourse('fetch_site_categories', params);
    if (gen !== ArkWebApiBridge.shared().getSessionGen()) {
      return false;
    }
    const root: Record<string, Object> | null = res.ok ? asRecord(res.data) : null;
    const allowed: boolean = readBool(root, 'canCreateTag', false);
    SearchService.tagPermissions.put(key, allowed, root === null ? 60000 : 300000);
    return allowed;
  }

  static async searchTags(
    query: string,
    categoryId: number,
    selectedTags: string[],
    browse: boolean,
    callDiscourse: (op: string, params: Record<string, Object>) => Promise<DiscourseCallResult>,
    selectedTagIds?: Record<string, number>
  ): Promise<TagChoices | null> {
    const gen: number = ArkWebApiBridge.shared().getSessionGen();
    const term: string = query.trim().replace(/^#/, '').trim().toLowerCase();
    const cleanSelected: string[] = [];
    const seenSel: Set<string> = new Set<string>();
    for (let i = 0; i < selectedTags.length; i++) {
      const clean: string = selectedTags[i].trim().replace(/^#/, '').trim();
      const lower: string = clean.toLowerCase();
      if (clean.length > 0 && !seenSel.has(lower)) {
        seenSel.add(lower);
        cleanSelected.push(clean);
      }
    }
    const resolvedIds: number[] = [];
    let allIdsResolved: boolean = cleanSelected.length > 0;
    if (selectedTagIds !== undefined) {
      for (let i = 0; i < cleanSelected.length; i++) {
        const name: string = cleanSelected[i];
        const rawId: number = selectedTagIds[name] ?? selectedTagIds[name.toLowerCase()] ?? 0;
        if (Number.isInteger(rawId) && rawId > 0) {
          resolvedIds.push(rawId);
        } else {
          allIdsResolved = false;
        }
      }
    } else {
      allIdsResolved = false;
    }
    const sortedLower: string[] = cleanSelected.map((t: string) => t.toLowerCase()).sort();
    const sortedIds: string = allIdsResolved ? resolvedIds.slice().sort((a: number, b: number) => a - b).join(',') : '';
    const key: string = gen.toString() + '|' + (browse ? 'browse' : ('cat:' + categoryId.toString())) +
      '|' + term + '|' + sortedLower.join(',') + '|' + sortedIds;
    const cached = SearchService.tagSearchCache.get(key);
    if (cached) {
      return cached;
    }
    const params: Record<string, Object> = {};
    params['query'] = term;
    params['lowercaseQuery'] = true;
    params['background'] = true;
    let res: DiscourseCallResult;
    if (browse) {
      params['maxResults'] = 100;
      params['allowEmptyQuery'] = true;
      res = await callDiscourse('search_browse_tags', params);
    } else {
      params['categoryId'] = categoryId;
      params['selectedTags'] = cleanSelected;
      if (allIdsResolved && resolvedIds.length === cleanSelected.length) {
        params['selectedTagIds'] = resolvedIds;
      }
      params['prioritizeRecentWhenBlank'] = true;
      params['allowLimit5Fallback'] = true;
      res = await callDiscourse('fetch_category_allowed_tags', params);
    }
    if (gen !== ArkWebApiBridge.shared().getSessionGen() || !res.ok) {
      return null;
    }
    const root: Record<string, Object> | null = asRecord(res.data);
    if (root === null) {
      return null;
    }
    const choices = new TagChoices();
    choices.requiredGroup = readStr(root, 'requiredGroup', '').trim();
    choices.forbiddenMessage = readStr(root, 'forbiddenMessage', '').trim();
    if (choices.forbiddenMessage.length === 0 && readBool(root, 'forbidden', false)) {
      choices.forbiddenMessage = '该版块限制使用此标签';
    }
    choices.maxTags = Math.max(0, readNum(root, 'maxTagsPerTopic', 5));
    if (browse) {
      for (const item of asArray(root['tags'])) {
        const rec = asRecord(item);
        if (!rec) {
          continue;
        }
        const name: string = readStr(rec, 'name', '').trim();
        if (name.length === 0) {
          continue;
        }
        const cnt: number = Math.max(0, readNum(rec, 'count', 0));
        choices.browseOptions.push(new SearchTagItem(name, cnt));
        choices.tagCounts[name] = cnt;
        choices.tags.push(name);
      }
    } else {
      for (const item of asArray(root['options'])) {
        const rec = asRecord(item);
        if (!rec) {
          continue;
        }
        const name: string = readStr(rec, 'name', '').trim();
        if (name.length === 0) {
          continue;
        }
        const idNum: number = readNum(rec, 'id', 0);
        if (Number.isInteger(idNum) && idNum > 0) {
          choices.tagIds[name] = idNum;
          choices.tagIds[name.toLowerCase()] = idNum;
        }
        const cnt: number = Math.max(0, readNum(rec, 'count', 0));
        choices.tagCounts[name] = cnt;
        if (readBool(rec, 'disabled', false)) {
          choices.disabled.push(name);
          choices.disabledReasons.push(readNonEmptyStr(rec, 'reason', '此分类不可选择该标签'));
        }
        choices.tags.push(name);
      }
    }
    SearchService.tagSearchCache.put(key, choices, browse ? 300000 : 30000);
    return choices;
  }

  static async searchDirectoryUsers(
    term: string,
    limit: number,
    callDiscourse: (op: string, params: Record<string, Object>) => Promise<DiscourseCallResult>,
    surfaceChallenge: boolean = false
  ): Promise<ApiResult<GlobalSearchBundle>> {
    const clean: string = term.trim().replace(/^[@＠]+/, '').trim();
    const bundle: GlobalSearchBundle = new GlobalSearchBundle();
    if (clean.length === 0) {
      return new ApiResult<GlobalSearchBundle>(true, bundle, 200);
    }
    const cap: number = Math.max(1, Math.min(30, limit));
    const unavailable: string = '用户搜索暂不可用，请稍后重试';
    try {
      const gen: number = ArkWebApiBridge.shared().getSessionGen();
      const key: string = gen.toString() + '|dir|' + clean.toLowerCase() + '|' + cap.toString();
      const cached = SearchService.fullSearchCache.get(key);
      if (cached) {
        return new ApiResult<GlobalSearchBundle>(true, cached, 200);
      }
      const params: Record<string, Object> = {};
      params['term'] = clean;
      params['limit'] = cap;
      params['background'] = true;
      const res: DiscourseCallResult = await callDiscourse('search_directory_users', params);
      if (gen !== ArkWebApiBridge.shared().getSessionGen() || !res.ok) {
        if (surfaceChallenge && res.isChallenge) {
          return new ApiResult<GlobalSearchBundle>(
            false,
            null,
            res.status,
            '需要完成站点安全验证后继续搜索',
            true,
            false
          );
        }
        return new ApiResult<GlobalSearchBundle>(
          false,
          null,
          res.status,
          surfaceChallenge && res.errorMessageZh.trim().length > 0 ? res.errorMessageZh : unavailable
        );
      }
      const root: Record<string, Object> | null = asRecord(res.data);
      if (root === null || !Array.isArray(root['users'])) {
        return new ApiResult<GlobalSearchBundle>(false, null, res.status, unavailable);
      }
      const rawUsers: Object[] = asArray(root['users']);
      for (let i = 0; i < rawUsers.length; i++) {
        const rec: Record<string, Object> | null = asRecord(rawUsers[i]);
        if (rec === null) {
          continue;
        }
        const user: TopicUser = DiscourseMappers.mapDiscourseTopicUser(rec);
        user.username = user.username.trim();
        if (user.username.length === 0) {
          continue;
        }
        if (user.avatarTemplate.length > 0) {
          AvatarCache.cache(user.username, user.avatarTemplate);
        }
        bundle.users.push(user);
      }
      SearchService.fullSearchCache.put(key, bundle, 30000);
      return new ApiResult<GlobalSearchBundle>(true, bundle, 200);
    } catch (_err) {
      return new ApiResult<GlobalSearchBundle>(false, null, 0, unavailable);
    }
  }
}
