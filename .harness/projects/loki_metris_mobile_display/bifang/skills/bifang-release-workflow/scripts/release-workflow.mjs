import fs from 'node:fs';
import { createHash } from 'node:crypto';

const notesPath = 'release-notes.json';
const contextPath = '.harness/release-context.json';

function projectPath(member, file) {
  return member ? member.directory + '/' + file : file;
}

// Verify the blob at the tag as well as its checkout, including older autocrlf workspaces.
function archiveMatches(driver, head, member, file, archive, sha256) {
  const blob = driver.oid(head + ':' + projectPath(member, archive.path));
  if (!blob || !fs.lstatSync(file, { throwIfNoEntry: false })?.isFile()) return false;
  let bytes = fs.readFileSync(file);
  if (sha256(bytes) !== archive.sha256) {
    bytes = Buffer.from(bytes.toString('utf8').replaceAll('\r\n', '\n'));
    if (sha256(bytes) !== archive.sha256) return false;
  }
  const hash = createHash(blob.length === 64 ? 'sha256' : 'sha1');
  return hash.update('blob ' + bytes.length + '\0').update(bytes).digest('hex') === blob;
}

function defaultTag(member, { version, date, channel }) {
  const prefix = member ? member.id + '/v' : 'v';
  const suffix = channel === 'release' ? '' : channel + '.';
  return prefix + version + '-' + suffix + date.replaceAll('-', '');
}

function verifyMemberTag(member, tag) {
  if (tag !== undefined && member && !tag.startsWith(member.id + '/')) {
    throw new Error('Workspace 发布标签须使用成员前缀 ' + member.id + '/');
  }
}

/** Bind source promotion and tagged package delivery to the Harness-selected project. */
export function createReleaseWorkflow({
  digest, ordinaryPath, projectRoot, readJson, sha256,
  readLayer, releaseProject, releaseGit, projectFramework, verifyFramework, projectChecks, readProjectVersion,
  readReleaseRequest, releaseStages, releaseGateConfiguration, releaseGateResults,
  testProjectUnits, resolvePackageRoute, applyPackage, startReleaseFix,
}) {
  async function prepareRelease({ catalog, values }) {
    if (!values.request) throw new Error('需要 --request <发布 JSON>');
    const root = projectRoot(values.root);
    const state = releaseProject(catalog, root);
    const { layer, plan, member } = state;
    const input = readJson(values.request);
    const choice = await readReleaseRequest(input, plan, catalog);
    const driver = await releaseGit(state, root, choice.channel);
    if (typeof driver.releaseSource !== 'function' || typeof driver.publishRelease !== 'function') {
      throw new Error('远端源码发布需要新版 git.release，请预览并应用成员 upgrade');
    }
    const source = driver.releaseSource(choice.remote, choice.branch);
    const review = choice.gates.semanticReview;
    if (review.enabled && review.evidence.sourceHead !== source.head) {
      throw new Error('语义审查证据未绑定本次远端源码提交 ' + source.head);
    }
    const candidate = choice.tag ?? (choice.version === undefined ? undefined : defaultTag(member, choice));
    verifyMemberTag(member, candidate);
    const expectedRefs = driver.planReleaseRefs(source, choice.channel, candidate);
    const release = {
      schemaVersion: 3, branch: source.branch, remote: source.remote, sourceHead: source.head,
      channel: choice.channel, channelRef: choice.channel, date: choice.date, gates: choice.gates,
      selectionSha256: layer.sha256,
      ...(choice.version === undefined ? {} : { version: choice.version }),
      ...(candidate === undefined ? {} : { tag: candidate }),
      ...(member ? { project: member.id } : {}),
    };
    const fingerprint = digest({ release, expectedRefs });
    const preview = { root, release, expectedRefs, sha256: fingerprint };
    if (values.apply === undefined) {
      // Keep the digest independent of the checkout. Display a computed tag only when
      // the local version readers can inspect the checked source commit.
      if (choice.version === undefined && driver.oid('HEAD') === source.head) {
        let clean = false;
        try { clean = driver.inspectBranch().head === source.head; } catch { /* apply checks worktree state */ }
        if (clean) {
          const { version } = await readProjectVersion(root, plan, choice.channel);
          const resolved = await readReleaseRequest({ ...input, date: choice.date }, plan, catalog, { defaultVersion: version });
          preview.release = { ...release, version, tag: candidate ?? defaultTag(member, resolved) };
        }
      }
      return { status: 'preview', ...preview };
    }
    if (values.apply !== fingerprint) throw new Error('发布预览摘要不匹配，源分支或发布引用可能已变化，请重新预览');

    return driver.withLock(async () => {
      driver.syncReleaseSource(source);
      if (readLayer(root)?.sha256 !== layer.sha256) {
        throw new Error('远端主分支的受管工程层与预览不同，请从已同步的主分支重新预览');
      }
      const framework = projectFramework(root);
      const { version } = await readProjectVersion(root, plan, choice.channel);
      const resolvedChoice = await readReleaseRequest({ ...input, date: choice.date }, plan, catalog, { defaultVersion: version });
      const tag = candidate ?? defaultTag(member, resolvedChoice);
      const prepared = { ...release, tag, version,
        ...(framework.libraries.length ? { framework: framework.libraries } : {}) };
      const refsForTag = driver.planReleaseRefs(source, choice.channel, tag);
      if (refsForTag.localChannel !== expectedRefs.localChannel || refsForTag.remoteChannel !== expectedRefs.remoteChannel ||
          (candidate !== undefined && digest(refsForTag) !== digest(expectedRefs))) {
        throw new Error('发布渠道或标签已改变，请重新预览');
      }
      const outcome = { ...preview, release: prepared };
      let verification;
      try {
        const checks = await projectChecks(root, plan, framework);
        const config = releaseGateConfiguration(root, checks, prepared);
        verification = releaseGateResults(root, config, prepared, testProjectUnits(root, checks, config));
      } catch (error) {
        if (error.code !== 'BIFANG_STAGE_CHECK_FAILED' || typeof startReleaseFix !== 'function') throw error;
        let fix;
        try {
          fix = await startReleaseFix(driver, source);
        } catch (fixError) {
          throw new Error(error.message + '\n创建修复分支受阻：' + fixError.message, { cause: error });
        }
        return { status: 'needs-fix', ...outcome, fix, failure: { message: error.message } };
      }
      verifyFramework(root, prepared.framework);
      const published = driver.publishRelease(source, choice.channel, tag, refsForTag);
      return { status: 'released', ...outcome, head: source.head, verification, ...published };
    });
  }

  async function packageTaggedSource({ catalog, values }) {
    const { tag, stage, capability, target, e2e } = values;
    if (typeof tag !== 'string' || !tag || typeof capability !== 'string' || !capability ||
        typeof target !== 'string' || !target || !releaseStages.includes(stage)) {
      throw new Error('打包指定发布需要 --tag <标签> --stage <test|beta|release> --capability <能力 ID> --target <目标>');
    }
    if (typeof applyPackage !== 'function') throw new Error('请更新 Harness 以执行统一构建和产物收集');
    const root = projectRoot(values.root);
    const state = releaseProject(catalog, root);
    const { plan, layer, member } = state;
    verifyMemberTag(member, tag);
    const driver = await releaseGit(state, root, stage);
    if (typeof driver.inspectTaggedSource !== 'function') throw new Error('请升级 git.release 以校验打包标签');
    const { head } = driver.inspectTaggedSource(tag);
    const framework = projectFramework(root);
    const { version } = await readProjectVersion(root, plan, stage);
    const { route, skill, form } = await resolvePackageRoute(catalog, root, plan,
      { capability, target, version, stage });
    if ((route.notesInputs || route.requiresReleaseNotes) && !driver.oid(head + ':' + projectPath(member, notesPath))) {
      throw new Error('所选打包目标需要标签中已提交的 release-notes.json，请先通过 PR 合入更新日志并重新发布');
    }
    const gates = { e2e: { enabled: e2e === true }, semanticReview: { enabled: false } };
    const release = {
      schemaVersion: 3, channel: stage, channelRef: stage, sourceHead: head, tag, version, gates,
      selectionSha256: layer.sha256, ...(member ? { project: member.id } : {}),
      ...(framework.libraries.length ? { framework: framework.libraries } : {}),
    };
    const checks = await projectChecks(root, plan, framework);
    const config = releaseGateConfiguration(root, checks, release);
    const preview = {
      releaseHead: head, tag, stage, version, gates, inventorySha256: layer.sha256,
      ...(release.project ? { project: release.project } : {}),
      ...(release.framework ? { framework: release.framework } : {}),
      route: { ...route, action: 'package', capability, target, skill, ...(form ? { form } : {}) },
    };
    const expected = digest(preview);
    if (values.apply === undefined) return { status: 'preview', sha256: expected, ...preview };
    if (values.apply !== expected) throw new Error('交付预览摘要不匹配');
    return applyPackage({ catalog, root, release, preview, checks, config, driver });
  }

  async function shippingRoute(catalog, root, state, { after, version, channel }) {
    if (after.action === 'none') return null;
    if (after.action === 'push') {
      state.driver.remoteKnown(after.remote);
      return { action: 'push', remote: after.remote };
    }
    if (typeof applyPackage !== 'function') throw new Error('请更新 Harness 以执行本次统一构建和产物收集');
    const { capability, target } = after;
    const { route, skill, form } = await resolvePackageRoute(catalog, root, state.plan,
      { capability, target, version, stage: channel });
    return { ...route, action: 'package', capability, target, skill, ...(form ? { form } : {}) };
  }

  async function shipRelease({ catalog, values, packageOnly = false }) {
    if ([values.tag, values.stage, values.capability, values.target, values.e2e].some(value => value !== undefined)) {
      return packageTaggedSource({ catalog, values });
    }
    const root = projectRoot(values.root);
    const release = readJson(ordinaryPath(root, contextPath));
    if (packageOnly && release.after?.action !== 'package') throw new Error('build 需要已登记的 package 构建动作');
    if (!releaseStages.includes(release.channel)) throw new Error('发布上下文需要 test、beta 或 release 阶段');
    const state = releaseProject(catalog, root);
    if (state.member && (release.project !== state.member.id || !release.channelRef || !release.tag)) {
      throw new Error('发布上下文与 Workspace 子项目不匹配');
    }
    const framework = projectFramework(root);
    if (digest(framework.libraries) !== digest(release.framework ?? [])) {
      throw new Error('Workspace 的 framework 源码与发布版本不一致');
    }
    const driver = await releaseGit(state, root, release.channel);
    const routes = await shippingRoute(catalog, root, { ...state, driver }, release);
    const { layer, plan } = state;
    const checkoutChannel = release.channelRef ?? (state.member ? state.member.id + '/' + release.channel : release.channel);
    if (routes?.action === 'push') {
      if (!['main', 'master'].includes(release.branch) || checkoutChannel !== release.channel) {
        throw new Error('发布推送必须从 main 或 master 到与渠道同名的分支');
      }
      driver.assertPushAllowed(routes.remote, checkoutChannel);
    }
    const inspectSource = () => driver.inspectShip(release.branch, checkoutChannel, release.tag);
    const position = inspectSource();
    const archive = release.recordsArchive;
    if ((release.schemaVersion >= 2 || archive) &&
        (!archive || typeof archive.path !== 'string' || !/^docs\/releases\/[a-zA-Z0-9._-]+\.md$/u.test(archive.path) ||
         !archiveMatches(driver, position.head, state.member, ordinaryPath(root, archive.path), archive, sha256))) {
      throw new Error('无法复核发布标签中的工程记录归档');
    }
    if (!routes || position.tagged !== position.head || position.parent !== release.sourceHead ||
        release.selectionSha256 !== layer.sha256 || release.version !== (await readProjectVersion(root, plan, release.channel)).version ||
        sha256(fs.readFileSync(ordinaryPath(root, notesPath))) !== release.notesSha256) {
      throw new Error('发布状态、标签、版本、发布后动作或更新日志无法复核');
    }
    const checks = await projectChecks(root, plan, framework);
    const config = releaseGateConfiguration(root, checks, release);
    const preview = { releaseHead: position.head, tag: release.tag, stage: release.channel, route: routes,
      ...(archive ? { recordsArchive: archive } : {}),
      gates: release.gates ?? null, ...(release.framework ? { framework: release.framework } : {}) };
    const expected = digest(preview);
    if (values.apply === undefined) return { status: 'preview', sha256: expected, ...preview };
    if (values.apply !== expected) throw new Error('交付预览摘要不匹配');
    if (routes.action === 'package') {
      return applyPackage({ catalog, root, release, preview, checks, config, driver });
    }
    return driver.withLock(async () => {
      const verifySource = () => {
        const now = inspectSource();
        if (now.head !== position.head || now.tagged !== position.head) throw new Error('发布引用发生变化');
        verifyFramework(root, release.framework);
      };
      verifySource();
      const unit = testProjectUnits(root, checks, config);
      verifySource();
      const verification = releaseGateResults(root, config, release, unit);
      verifySource();
      return { status: 'refs-verified', ...preview, verification,
        refs: driver.publish(routes.remote, release.branch, release.channelRef ?? release.channel, release.tag,
          position.head, { includeBranch: false }) };
    });
  }

  return { prepareRelease, shipRelease, buildsWithHarness: true, usesRemoteSource: true };
}
