import { defineComponent, ref, computed } from 'vue'
import { Button, Modal, message, Dropdown } from 'ant-design-vue'
import { commands, ZipDownloadInfo } from '../bindings.ts'

export default defineComponent({
  name: 'ZipDownloadButton',
  props: {
    comicId: {
      type: Number,
      required: true,
    },
    comicTitle: {
      type: String,
      required: true,
    },
  },
  setup(props) {
    const zipInfo = ref<ZipDownloadInfo | null>(null)
    const loading = ref(false)
    const downloading = ref(false)
    const modalVisible = ref(false)

    const handleZipDownload = async () => {
      console.log('ZIP下载按钮被点击，comicId:', props.comicId, 'comicTitle:', props.comicTitle)
      
      // 先测试获取ZIP下载信息
      try {
        console.log('测试获取ZIP下载信息...')
        const zipInfoResult = await commands.getZipDownloadInfo(props.comicId)
        console.log('ZIP下载信息获取结果:', zipInfoResult)
        
        if (zipInfoResult.status === 'ok') {
          console.log('可用的下载源:', zipInfoResult.data.zip_urls)
        } else {
          console.error('获取ZIP下载信息失败:', zipInfoResult.error)
          message.error('获取ZIP下载信息失败: ' + zipInfoResult.error.err_message)
          return
        }
      } catch (error) {
        console.error('获取ZIP下载信息异常:', error)
        message.error('获取ZIP下载信息异常: ' + error)
        return
      }
      
      loading.value = true
      try {
        // 直接添加到下载队列，优先选择本地下载
        console.log('开始调用addZipDownloadTask命令')
        const result = await commands.addZipDownloadTask(
          props.comicId,
          props.comicTitle,
          '本地下載一' // 优先选择本地下载
        )
        
        console.log('addZipDownloadTask命令返回结果:', result)
        if (result.status === 'ok') {
          message.success('ZIP下载任务已添加到队列')
          console.log('ZIP下载任务添加成功')
        } else {
          console.error('ZIP下载任务添加失败:', result.error)
          message.error(result.error.err_message)
        }
      } catch (error) {
        console.error('添加ZIP下载任务失败:', error)
        message.error('添加ZIP下载任务失败: ' + error)
      } finally {
        loading.value = false
      }
    }

    const handleShowOptions = async () => {
      loading.value = true
      try {
        const result = await commands.getZipDownloadInfo(props.comicId)
        if (result.status === 'ok') {
          zipInfo.value = result.data
          modalVisible.value = true
        } else {
          message.error(result.error.err_message)
        }
      } catch (error) {
        console.error('获取ZIP下载信息失败:', error)
        message.error('获取ZIP下载信息失败')
      } finally {
        loading.value = false
      }
    }

    const downloadZip = async (_zipUrl: string) => {
      downloading.value = true
      modalVisible.value = false
      
      try {
        const result = await commands.addZipDownloadTask(
          props.comicId,
          props.comicTitle,
          null // 让后端自动选择下载源
        )
        
        if (result.status === 'ok') {
          message.success('ZIP下载任务已添加到队列')
        } else {
          message.error(result.error.err_message)
        }
      } catch (error) {
        console.error('添加ZIP下载任务失败:', error)
        message.error('添加ZIP下载任务失败')
      } finally {
        downloading.value = false
      }
    }

    const buttonText = computed(() => {
      if (downloading.value) return '下载中...'
      if (loading.value) return '获取中...'
      return 'ZIP下载'
    })

    const menuItems = [
      {
        key: 'queue',
        label: '加入下载队列（推荐）',
        onClick: handleZipDownload,
      },
      {
        key: 'options',
        label: '选择下载源',
        onClick: handleShowOptions,
      },
    ]

    return () => (
      <div>
        <Dropdown
          menu={{ items: menuItems }}
          trigger={['click']}
        >
          <Button
            type="primary"
            size="small"
            loading={loading.value || downloading.value}
            onClick={handleZipDownload} // 直接点击主按钮触发下载
          >
            {buttonText.value}
          </Button>
        </Dropdown>

        <Modal
          title="选择下载源"
          visible={modalVisible.value}
          onCancel={() => (modalVisible.value = false)}
          footer={null}
        >
          <div class="zip-download-options">
            {zipInfo.value?.zip_urls.map((zipUrl, index: number) => (
              <Button
                key={index}
                type="primary"
                block
                class="mb-2"
                onClick={() => downloadZip(zipUrl.url)}
              >
                {zipUrl.name}
              </Button>
            ))}
          </div>
        </Modal>
      </div>
    )
  },
})
