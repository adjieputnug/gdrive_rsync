#include <KOverlayIconPlugin>
#include <KPluginFactory>

#include <QDBusConnection>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QUrl>

class GdriveOverlayPlugin : public KOverlayIconPlugin
{
    Q_OBJECT

public:
    explicit GdriveOverlayPlugin(QObject *parent = nullptr, const QVariantList &args = {})
        : KOverlayIconPlugin(parent)
    {
        Q_UNUSED(args);

        const QString home = QDir::homePath();
        m_mountRoot = qEnvironmentVariable("GDRIVE_MOUNT", home + QStringLiteral("/GoogleDrive"));
        while (m_mountRoot.endsWith(QLatin1Char('/')) && m_mountRoot.size() > 1) {
            m_mountRoot.chop(1);
        }
        m_mountCanonical = QFileInfo(m_mountRoot).canonicalFilePath();
        while (m_mountCanonical.endsWith(QLatin1Char('/')) && m_mountCanonical.size() > 1) {
            m_mountCanonical.chop(1);
        }

        m_remote = qEnvironmentVariable("GDRIVE_REMOTE", QStringLiteral("gdrive"));
        if (m_remote.trimmed().isEmpty()) {
            m_remote = QStringLiteral("gdrive");
        }

        const QString cacheHome = qEnvironmentVariable("XDG_CACHE_HOME", home + QStringLiteral("/.cache"));
        m_cacheRoot = cacheHome + QStringLiteral("/rclone");

        const QString dataHome = qEnvironmentVariable("XDG_DATA_HOME", home + QStringLiteral("/.local/share"));
        m_pinnedPath = dataHome + QStringLiteral("/gdrive-sync-monitor/pinned.json");

        QDBusConnection::sessionBus().connect(
            QString(),
            QStringLiteral("/local/gdrive/SyncMonitor"),
            QStringLiteral("local.gdrive.SyncMonitor"),
            QStringLiteral("StatusChanged"),
            this,
            SLOT(onStatusChanged(QString)));
    }

    QStringList getOverlays(const QUrl &url) override
    {
        if (!url.isLocalFile()) {
            return {};
        }

        const QString rel = relativeInMount(url.toLocalFile());
        if (rel.isEmpty()) {
            return {};
        }

        const QFileInfo fi(url.toLocalFile());
        if (fi.isDir()) {
            refreshPinnedCache();
            if (isPathPinned(rel)) {
                return {QStringLiteral("gdrive-offline-available")};
            }
            return {QStringLiteral("gdrive-cloud-only")};
        }

        if (isFileCachedOffline(rel)) {
            return {QStringLiteral("gdrive-offline-available")};
        }
        return {QStringLiteral("gdrive-cloud-only")};
    }

private Q_SLOTS:
    void onStatusChanged(const QString &path)
    {
        refreshPinnedCache(true);
        const QUrl url = QUrl::fromLocalFile(path);
        Q_EMIT overlaysChanged(url, getOverlays(url));
    }

private:
    QString relativeInMount(QString localPath) const
    {
        while (localPath.endsWith(QLatin1Char('/')) && localPath.size() > 1) {
            localPath.chop(1);
        }

        auto stripRoot = [&](const QString &root) -> QString {
            if (root.isEmpty()) {
                return {};
            }
            if (localPath == root) {
                return {};
            }
            const QString prefix = root + QLatin1Char('/');
            if (localPath.startsWith(prefix)) {
                return localPath.mid(prefix.size());
            }
            return {};
        };

        QString rel = stripRoot(m_mountRoot);
        if (!rel.isEmpty()) {
            return rel;
        }
        if (!m_mountCanonical.isEmpty()) {
            rel = stripRoot(m_mountCanonical);
        }
        return rel;
    }

    void refreshPinnedCache(bool force = false)
    {
        const QFileInfo fi(m_pinnedPath);
        if (!fi.exists()) {
            m_pinned.clear();
            m_pinnedMtime = QDateTime();
            return;
        }
        const QDateTime mtime = fi.lastModified();
        if (!force && mtime == m_pinnedMtime) {
            return;
        }
        m_pinnedMtime = mtime;
        m_pinned.clear();

        QFile f(m_pinnedPath);
        if (!f.open(QIODevice::ReadOnly)) {
            return;
        }
        const QJsonDocument doc = QJsonDocument::fromJson(f.readAll());
        if (!doc.isArray()) {
            return;
        }
        const QJsonArray arr = doc.array();
        for (const QJsonValue &val : arr) {
            if (val.isString()) {
                QString p = val.toString();
                while (p.startsWith(QLatin1Char('/'))) {
                    p.remove(0, 1);
                }
                while (p.endsWith(QLatin1Char('/'))) {
                    p.chop(1);
                }
                if (!p.isEmpty()) {
                    m_pinned.insert(p);
                }
            }
        }
    }

    bool isPathPinned(const QString &rel) const
    {
        if (m_pinned.contains(rel)) {
            return true;
        }
        int slash = rel.lastIndexOf(QLatin1Char('/'));
        while (slash > 0) {
            const QString parent = rel.left(slash);
            if (m_pinned.contains(parent)) {
                return true;
            }
            slash = parent.lastIndexOf(QLatin1Char('/'));
        }
        return false;
    }

    bool isFileCachedOffline(const QString &rel) const
    {
        const QString vfsFile = m_cacheRoot + QStringLiteral("/vfs/") + m_remote + QLatin1Char('/') + rel;
        const QFileInfo vfsInfo(vfsFile);
        if (!vfsInfo.exists() || !vfsInfo.isFile()) {
            return false;
        }

        const QString metaFile = m_cacheRoot + QStringLiteral("/vfsMeta/") + m_remote + QLatin1Char('/') + rel;
        QFile mf(metaFile);
        if (!mf.open(QIODevice::ReadOnly)) {
            return false;
        }
        const QJsonDocument doc = QJsonDocument::fromJson(mf.readAll());
        if (!doc.isObject()) {
            return false;
        }
        const QJsonObject obj = doc.object();
        const qint64 totalSize = obj.value(QStringLiteral("Size")).toInteger(-1);
        if (totalSize < 0) {
            return false;
        }
        if (totalSize == 0) {
            return true;
        }
        if (vfsInfo.size() < totalSize) {
            return false;
        }
        if (obj.value(QStringLiteral("Dirty")).toBool(false)) {
            return true;
        }

        qint64 cachedSum = 0;
        const QJsonArray ranges = obj.value(QStringLiteral("Rs")).toArray();
        for (const QJsonValue &r : ranges) {
            if (r.isObject()) {
                cachedSum += r.toObject().value(QStringLiteral("Size")).toInteger(0);
            }
        }
        return cachedSum >= totalSize;
    }

    QString m_mountRoot;
    QString m_mountCanonical;
    QString m_remote;
    QString m_cacheRoot;
    QString m_pinnedPath;
    QSet<QString> m_pinned;
    QDateTime m_pinnedMtime;
};

K_PLUGIN_CLASS_WITH_JSON(GdriveOverlayPlugin, "gdrive_overlay.json")

#include "gdrive_overlay.moc"
