import { computed, defineComponent } from 'vue'
import { useStore } from '../store.ts'
import { ZipDownloadTask, commands } from '../bindings.ts'
import { Button, Progress, message } from 'ant-design-vue'
import { DeleteOutlined } from '@ant-design/icons-vue'

export default defineComponent({
  name: 'ZipDownloadProgresses',
  props: {
    showCompletedOnly: {
      type: Boolean,
      default: false,
    },
  },
  setup(props) {
    const store = useStore()

    const zipDownloadTasks = computed<[number, ZipDownloadTask][]>(() => {
      const allTasks = Array.from(store.zipDownloadTasks.entries())
        .sort((a, b) => b[1].comic_id - a[1].comic_id)
      
      if (props.showCompletedOnly) {
        // ZIP下载完成标签页：只显示已完成的任务
        return allTasks.filter(([_, task]) => task.state === 'Completed')
      } else {
        // ZIP下载标签页：显示除已完成外的所有任务
        return allTasks.filter(([_, task]) => task.state !== 'Completed')
      }
    })

    const getStatusText = (state: string) => {
      switch (state) {
        case 'Pending':
          return '排队中'
        case 'Downloading':
          return '下载中'
        case 'Completed':
          return '下载完成'
        case 'Failed':
          return '下载失败'
        case 'Cancelled':
          return '已取消'
        default:
          return '未知状态'
      }
    }

    const getStatusColor = (state: string) => {
      switch (state) {
        case 'Pending':
          return '#1890ff'
        case 'Downloading':
          return '#52c41a'
        case 'Completed':
          return '#52c41a'
        case 'Failed':
          return '#ff4d4f'
        case 'Cancelled':
          return '#d9d9d9'
        default:
          return '#d9d9d9'
      }
    }

    const formatBytes = (bytes: number) => {
      if (bytes === 0) return '0 B'
      const k = 1024
      const sizes = ['B', 'KB', 'MB', 'GB']
      const i = Math.floor(Math.log(bytes) / Math.log(k))
      return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i]
    }

    const handleCancel = async (comicId: number) => {
      try {
        const result = await commands.cancelZipDownloadTask(comicId)
        if (result.status === 'ok') {
          message.success('ZIP下载任务已取消')
          // 从store中移除任务
          store.zipDownloadTasks.delete(comicId)
        } else {
          message.error(result.error.err_message)
        }
      } catch (error) {
        console.error('取消ZIP下载任务失败:', error)
        message.error('取消ZIP下载任务失败')
      }
    }

    return () => (
      <div class="h-full">
        <div class="flex flex-col gap-2 overflow-auto p-2">
          {zipDownloadTasks.value.length === 0 ? (
            <div class="text-center text-gray-500 py-8">
              {props.showCompletedOnly ? '暂无已完成的ZIP下载任务' : '暂无ZIP下载任务'}
            </div>
          ) : (
            zipDownloadTasks.value.map(([comicId, task]) => (
              <div
                key={comicId}
                class="border border-gray-200 rounded-lg p-4 bg-white shadow-sm"
              >
                <div class="flex items-center justify-between mb-2">
                  <h3 class="text-lg font-medium text-gray-900 truncate">
                    {task.comic_title}
                  </h3>
                  <div class="flex items-center gap-2">
                    <span
                      class="px-2 py-1 rounded text-xs font-medium"
                      style={{ 
                        backgroundColor: getStatusColor(task.state) + '20',
                        color: getStatusColor(task.state)
                      }}
                    >
                      {getStatusText(task.state)}
                    </span>
                    {task.state === 'Pending' || task.state === 'Downloading' ? (
                      <Button
                        type="text"
                        size="small"
                        danger
                        icon={<DeleteOutlined />}
                        onClick={() => handleCancel(comicId)}
                      >
                        取消
                      </Button>
                    ) : null}
                  </div>
                </div>

                {task.state === 'Downloading' && task.total_bytes > 0 && (
                  <div class="mb-2">
                    <Progress
                      percent={Math.round(task.progress)}
                      size="small"
                      status="active"
                    />
                    <div class="flex justify-between text-xs text-gray-500 mt-1">
                      <span>{formatBytes(task.downloaded_bytes)}</span>
                      <span>{formatBytes(task.total_bytes)}</span>
                    </div>
                  </div>
                )}

                {task.state === 'Completed' && (
                  <div class="text-sm text-green-600">
                    ✓ 下载完成
                    {props.showCompletedOnly && (
                      <div class="text-xs text-gray-500 mt-1">
                        文件大小: {formatBytes(task.total_bytes)}
                      </div>
                    )}
                  </div>
                )}

                {task.state === 'Failed' && (
                  <div class="text-sm text-red-600">
                    ✗ 下载失败
                  </div>
                )}

                {task.state === 'Cancelled' && (
                  <div class="text-sm text-gray-500">
                    ⏹ 已取消
                  </div>
                )}
              </div>
            ))
          )}
        </div>
      </div>
    )
  },
})
