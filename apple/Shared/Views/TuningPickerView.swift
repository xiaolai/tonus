import SwiftUI
import TonusCore

private enum PickerRoute: Hashable {
    case family(String)
    case customEditor(CustomTuningRoute)
}

private struct CustomTuningRoute: Hashable, Identifiable {
    let id: String
    let sourcePresetId: String?
    let editingExisting: Bool
}

/// 2-level searchable, grouped & collapsible Tuning Picker (100% free, zero paywalls).
/// Supports all 10 instrument families, variant switching, paired 12-string course pills,
/// wrapped note+octave chips, and full persisted Custom Tuning CRUD.
public struct TuningPickerSheet: View {
    let store: TonusStore
    @Environment(\.dismiss) private var dismiss
    @State private var searchText = ""
    @State private var path: [PickerRoute] = []

    public init(store: TonusStore) {
        self.store = store
    }

    private var activeFamilyId: String {
        store.currentPreset?.resolvedFamily ?? "guitar"
    }

    private var trimmedSearch: String {
        searchText.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var searchResults: [TuningPresetModel] {
        TuningCatalogHelper.search(
            query: trimmedSearch,
            builtin: store.builtinPresets,
            custom: store.customTunings
        ) { preset in
            store.localizedPresetName(preset)
        }
    }

    public var body: some View {
        NavigationStack(path: $path) {
            VStack(spacing: TonusMetrics.spaceZero) {
                #if os(macOS)
                macSearchBar
                #endif
                if !trimmedSearch.isEmpty {
                    searchResultsList
                } else {
                    allInstrumentsList
                }
            }
            .navigationTitle(store.t("tuningPicker", "allInstruments", fallback: "All Instruments"))
            #if !os(macOS)
            .searchable(
                text: $searchText,
                prompt: store.t("tuningPicker", "searchPlaceholder", fallback: "Search instruments, tunings, or notes…")
            )
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(store.t("tuner", "close", fallback: "Close")) {
                        dismiss()
                    }
                    .keyboardShortcut(.cancelAction)
                }
            }
            .navigationDestination(for: PickerRoute.self) { route in
                switch route {
                case .family(let familyId):
                    if familyId == "custom" {
                        CustomTuningsListView(store: store, onSelectAndClose: selectAndClose, onOpenEditor: { route in
                            path.append(.customEditor(route))
                        })
                    } else {
                        FamilyTuningsView(
                            store: store,
                            familyId: familyId,
                            onSelectAndClose: selectAndClose,
                            onCustomize: { preset in
                                path.append(.customEditor(CustomTuningRoute(
                                    id: UUID().uuidString,
                                    sourcePresetId: preset.id,
                                    editingExisting: false
                                )))
                            }
                        )
                    }
                case .customEditor(let editorRoute):
                    CustomTuningEditorView(
                        store: store,
                        sourcePreset: editorRoute.sourcePresetId.flatMap { sid in store.presets.first { $0.id == sid } },
                        editingExisting: editorRoute.editingExisting,
                        onSaved: { selectNow in
                            if selectNow {
                                dismiss()
                            } else {
                                if !path.isEmpty { path.removeLast() }
                            }
                        },
                        onDeleted: {
                            if !path.isEmpty { path.removeLast() }
                        }
                    )
                }
            }
        }
        #if os(macOS)
        .frame(
            minWidth: TonusMetrics.tuningPickerMinWidth,
            idealWidth: TonusMetrics.tuningPickerIdealWidth,
            minHeight: TonusMetrics.tuningPickerMinHeight,
            idealHeight: TonusMetrics.tuningPickerIdealHeight
        )
        #else
        .tint(store.uiTint)
        #endif
        .onAppear {
            store.syncCustomTuningsFromKernel()
        }
    }

    #if os(macOS)
    private var macSearchBar: some View {
        HStack(spacing: TonusMetrics.spaceSM) {
            Image(systemName: "magnifyingglass")
                .font(.subheadline)
                .foregroundStyle(.secondary)
            TextField(
                store.t("tuningPicker", "searchPlaceholder", fallback: "Search instruments, tunings, or notes…"),
                text: $searchText
            )
            .textFieldStyle(.plain)
            .accessibilityIdentifier("tuning-picker-search-field")
            if !searchText.isEmpty {
                Button {
                    searchText = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
                .help(store.t("tuningPicker", "clearSearch", fallback: "Clear Search"))
                .accessibilityLabel(store.t("tuningPicker", "clearSearch", fallback: "Clear Search"))
            }
        }
        .padding(.horizontal, TonusMetrics.spaceMD)
        .padding(.vertical, TonusMetrics.spaceSM)
        .background(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                .fill(TonusSemanticColor.wellBackground)
        )
        .overlay(
            RoundedRectangle(cornerRadius: TonusMetrics.radiusSM, style: .continuous)
                .strokeBorder(TonusSemanticColor.separator.opacity(0.65), lineWidth: TonusMetrics.hairline)
        )
        .padding(.horizontal, TonusMetrics.spaceMD)
        .padding(.top, TonusMetrics.spaceSM)
        .padding(.bottom, TonusMetrics.spaceXS)
    }
    #endif

    private var allInstrumentsList: some View {
        List {
            Section {
                ForEach(store.tuningFamilies) { family in
                    let count = TuningCatalogHelper.count(in: family.id, builtin: store.builtinPresets, custom: store.customTunings)
                    let isActive = activeFamilyId == family.id
                    if family.id == "chromatic" {
                        Button {
                            if let chromatic = store.builtinPresets.first(where: { $0.id == "chromatic" }) {
                                selectAndClose(chromatic)
                            }
                        } label: {
                            familyRowContent(family: family, count: count, isActive: isActive, showsChevron: false)
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("tuning-family-\(family.id)")
                    } else {
                        Button {
                            path.append(.family(family.id))
                        } label: {
                            familyRowContent(family: family, count: count, isActive: isActive, showsChevron: true)
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("tuning-family-\(family.id)")
                    }
                }
            } footer: {
                Text(store.t("tuningPicker", "allIncludedFooter", fallback: "All instruments & tunings included"))
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .padding(.top, TonusMetrics.spaceXS)
            }
        }
        .listStyle(.inset)
    }

    private func familyRowContent(family: TuningFamilyDef, count: Int, isActive: Bool, showsChevron: Bool) -> some View {
        HStack(spacing: TonusMetrics.spaceMD) {
            Image(systemName: TuningCatalogHelper.familyIcon(for: family.id))
                .font(.body.weight(.semibold))
                .foregroundStyle(isActive ? store.palette.accentBright : .secondary)
                .frame(width: TonusMetrics.tuningPickerIconBoxSize, height: TonusMetrics.tuningPickerIconBoxSize)
                .background(
                    RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous)
                        .fill(isActive ? store.palette.accentSoft : TonusSemanticColor.wellBackground)
                )
            VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                Text(store.localizedFamilyName(family.id))
                    .font(.body.weight(.semibold))
                    .foregroundStyle(.primary)
                if family.id == "chromatic" {
                    EmptyView()
                } else if family.id == "custom" && count == 0 {
                    Text(store.t("tuningPicker", "customCountEmpty", fallback: "Create your own"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                } else {
                    Text(verbatim: String(format: store.t("tuningPicker", "presetsCount", fallback: "%d tunings"), count))
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }
            Spacer(minLength: TonusMetrics.spaceSM)
            if isActive {
                Image(systemName: "checkmark")
                    .font(.caption.weight(.bold))
                    .foregroundStyle(store.palette.accentBright)
            }
            if showsChevron {
                Image(systemName: "chevron.right")
                    .font(.system(size: TonusMetrics.tuningPickerChevronSize, weight: .semibold))
                    .foregroundStyle(.tertiary)
            }
        }
        #if os(macOS)
        .frame(minHeight: TonusMetrics.tuningPickerMacRowMinHeight)
        #else
        .frame(minHeight: TonusMetrics.touchMin)
        #endif
        .contentShape(Rectangle())
    }

    private var searchResultsList: some View {
        Group {
            if searchResults.isEmpty {
                VStack(spacing: TonusMetrics.spaceMD) {
                    Image(systemName: "magnifyingglass")
                        .font(.largeTitle)
                        .foregroundStyle(.tertiary)
                    Text(store.t("tuningPicker", "noResults", fallback: "No matching tunings"))
                        .font(.headline)
                        .foregroundStyle(.secondary)
                    Button(store.t("tuningPicker", "clearSearch", fallback: "Clear Search")) {
                        searchText = ""
                    }
                    .buttonStyle(.bordered)
                }
                .frame(maxWidth: .infinity, minHeight: TonusMetrics.tuningEmptyStateMinHeight)
            } else {
                List(searchResults) { preset in
                    TuningCatalogRow(
                        preset: preset,
                        title: store.localizedPresetName(preset),
                        subtitle: "\(store.localizedFamilyName(preset.resolvedFamily)) · \(store.localizedCategoryName(preset.resolvedCategory))",
                        palette: store.palette,
                        isSelected: preset.id == store.selectedPresetId,
                        customizeLabel: store.t("tuningPicker", "customize", fallback: "Customize…"),
                        onSelect: { selectAndClose(preset) },
                        onCustomize: preset.id == "chromatic" ? nil : {
                            path.append(.customEditor(CustomTuningRoute(
                                id: UUID().uuidString,
                                sourcePresetId: preset.id,
                                editingExisting: preset.isCustomPreset
                            )))
                        }
                    )
                }
                .listStyle(.inset)
            }
        }
    }

    private func selectAndClose(_ preset: TuningPresetModel) {
        store.selectPreset(preset)
        dismiss()
    }
}

private struct FamilyTuningsView: View {
    let store: TonusStore
    let familyId: String
    let onSelectAndClose: (TuningPresetModel) -> Void
    let onCustomize: (TuningPresetModel) -> Void

    @State private var selectedVariant: String = ""
    @State private var expandedCategories: Set<String> = []
    @State private var initialized = false

    private var familyBuiltins: [TuningPresetModel] {
        TuningCatalogHelper.presets(in: familyId, variant: nil, builtin: store.builtinPresets, custom: store.customTunings)
    }

    private var variants: [String] {
        TuningCatalogHelper.variants(for: familyId, presets: familyBuiltins)
    }

    private var filteredPresets: [TuningPresetModel] {
        guard variants.count >= 2, !selectedVariant.isEmpty else { return familyBuiltins }
        return familyBuiltins.filter { $0.variant == selectedVariant }
    }

    private var groupedSections: [(category: String, presets: [TuningPresetModel])] {
        TuningCatalogHelper.groupedByCategory(filteredPresets)
    }

    var body: some View {
        #if os(macOS)
        ScrollView {
            LazyVStack(alignment: .leading, spacing: TonusMetrics.spaceMD) {
                if variants.count >= 2 {
                    variantSwitcher
                }

                ForEach(groupedSections, id: \.category) { section in
                    let isStandard = section.category == "standard"
                    let isExp = isStandard || expandedCategories.contains(section.category)
                    VStack(alignment: .leading, spacing: TonusMetrics.spaceZero) {
                        if isStandard {
                            sectionHeader(category: section.category, count: section.presets.count)
                                .padding(.horizontal, TonusMetrics.spaceMD)
                                .padding(.vertical, TonusMetrics.spaceSM)
                        } else {
                            Button {
                                if isExp {
                                    expandedCategories.remove(section.category)
                                } else {
                                    expandedCategories.insert(section.category)
                                }
                            } label: {
                                HStack(spacing: TonusMetrics.spaceXS) {
                                    Image(systemName: isExp ? "chevron.down" : "chevron.right")
                                        .font(.system(size: TonusMetrics.tuningPickerChevronSize, weight: .semibold))
                                        .foregroundStyle(.secondary)
                                    sectionHeader(category: section.category, count: section.presets.count)
                                    Spacer()
                                }
                                .padding(.horizontal, TonusMetrics.spaceMD)
                                .padding(.vertical, TonusMetrics.spaceSM)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(store.localizedCategoryName(section.category))
                            .help(store.localizedCategoryName(section.category))
                            .accessibilityIdentifier("tuning-group-\(familyId)-\(section.category)")
                        }

                        if isExp {
                            ForEach(Array(section.presets.enumerated()), id: \.element.id) { idx, preset in
                                if idx > 0 || !isStandard {
                                    Divider() // faber-allow: semantic-separator
                                        .padding(.leading, TonusMetrics.spaceMD)
                                }
                                row(for: preset)
                                    .padding(.horizontal, TonusMetrics.spaceMD)
                                    .padding(.vertical, TonusMetrics.spaceSM)
                            }
                        }
                    }
                    .background(
                        RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                            .fill(TonusSemanticColor.wellBackground)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: TonusMetrics.radiusMD, style: .continuous)
                            .strokeBorder(TonusSemanticColor.separator.opacity(TonusMetrics.opacityMedium), lineWidth: TonusMetrics.hairline)
                    )
                }
            }
            .padding(TonusMetrics.spaceMD)
        }
        .navigationTitle(store.localizedFamilyName(familyId))
        .onAppear {
            guard !initialized else { return }
            initialized = true
            if let cur = store.currentPreset, cur.resolvedFamily == familyId {
                selectedVariant = variants.contains(cur.variant) ? cur.variant : (variants.first ?? "")
                if cur.resolvedCategory != "standard" {
                    expandedCategories.insert(cur.resolvedCategory)
                }
            } else {
                selectedVariant = variants.first ?? ""
            }
        }
        #else
        List {
            if variants.count >= 2 {
                Section {
                    variantSwitcher
                        .listRowInsets(EdgeInsets(
                            top: TonusMetrics.spaceXS,
                            leading: TonusMetrics.spaceMD,
                            bottom: TonusMetrics.spaceXS,
                            trailing: TonusMetrics.spaceMD
                        ))
                        .listRowBackground(Color.clear)
                }
            }

            ForEach(groupedSections, id: \.category) { section in
                if section.category == "standard" {
                    Section {
                        ForEach(section.presets) { preset in
                            row(for: preset)
                        }
                    } header: {
                        sectionHeader(category: section.category, count: section.presets.count)
                    }
                } else {
                    Section {
                        let isExp = expandedCategories.contains(section.category)
                        Button {
                            withAnimation(.easeInOut(duration: 0.16)) {
                                if isExp {
                                    expandedCategories.remove(section.category)
                                } else {
                                    expandedCategories.insert(section.category)
                                }
                            }
                        } label: {
                            HStack(spacing: TonusMetrics.spaceXS) {
                                Image(systemName: isExp ? "chevron.down" : "chevron.right")
                                    .font(.system(size: TonusMetrics.tuningPickerChevronSize, weight: .semibold))
                                    .foregroundStyle(.secondary)
                                sectionHeader(category: section.category, count: section.presets.count)
                                Spacer()
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(store.localizedCategoryName(section.category))
                        .help(store.localizedCategoryName(section.category))
                        .accessibilityIdentifier("tuning-group-\(familyId)-\(section.category)")
                        if isExp {
                            ForEach(section.presets) { preset in
                                row(for: preset)
                            }
                        }
                    }
                }
            }
        }
        .listStyle(.inset)
        .navigationTitle(store.localizedFamilyName(familyId))
        .onAppear {
            guard !initialized else { return }
            initialized = true
            if let cur = store.currentPreset, cur.resolvedFamily == familyId {
                selectedVariant = variants.contains(cur.variant) ? cur.variant : (variants.first ?? "")
                if cur.resolvedCategory != "standard" {
                    expandedCategories.insert(cur.resolvedCategory)
                }
            } else {
                selectedVariant = variants.first ?? ""
            }
        }
        #endif
    }

    @ViewBuilder
    private var variantSwitcher: some View {
        ViewThatFits(in: .horizontal) {
            Picker(store.localizedFamilyName(familyId), selection: $selectedVariant) {
                ForEach(variants, id: \.self) { variant in
                    Text(store.localizedVariantName(variant)).tag(variant)
                }
            }
            .pickerStyle(.segmented)
            .labelsHidden()

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: TonusMetrics.spaceXS) {
                    ForEach(variants, id: \.self) { variant in
                        let active = selectedVariant == variant
                        Button {
                            selectedVariant = variant
                        } label: {
                            Text(store.localizedVariantName(variant))
                                .font(.subheadline.weight(active ? .semibold : .regular))
                                .padding(.horizontal, TonusMetrics.spaceMD)
                                .padding(.vertical, TonusMetrics.spaceXS)
                                .foregroundStyle(active ? store.palette.accentContrast : .primary)
                                .background(
                                    Capsule(style: .continuous)
                                        .fill(active ? store.palette.accent : TonusSemanticColor.wellBackground)
                                )
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
        .onChange(of: selectedVariant) { _, newVar in
            if let cur = store.currentPreset,
               cur.resolvedFamily == familyId,
               cur.variant == newVar,
               cur.resolvedCategory != "standard" {
                expandedCategories.insert(cur.resolvedCategory)
            }
        }
    }

    private func binding(for category: String) -> Binding<Bool> {
        Binding(
            get: { expandedCategories.contains(category) },
            set: { expand in
                if expand { expandedCategories.insert(category) } else { expandedCategories.remove(category) }
            }
        )
    }

    private func sectionHeader(category: String, count: Int) -> some View {
        HStack(spacing: TonusMetrics.spaceXS) {
            Text(store.localizedCategoryName(category))
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(.primary)
            Text(verbatim: "· \(count)")
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)
        }
    }

    private func row(for preset: TuningPresetModel) -> some View {
        TuningCatalogRow(
            preset: preset,
            title: store.localizedPresetName(preset),
            subtitle: nil,
            palette: store.palette,
            isSelected: preset.id == store.selectedPresetId,
            customizeLabel: store.t("tuningPicker", "customize", fallback: "Customize…"),
            onSelect: { onSelectAndClose(preset) },
            onCustomize: { onCustomize(preset) }
        )
    }
}

private struct CustomTuningsListView: View {
    let store: TonusStore
    let onSelectAndClose: (TuningPresetModel) -> Void
    let onOpenEditor: (CustomTuningRoute) -> Void

    @State private var deleteCandidate: TuningPresetModel?

    var body: some View {
        List {
            Section {
                Button {
                    onOpenEditor(CustomTuningRoute(id: UUID().uuidString, sourcePresetId: nil, editingExisting: false))
                } label: {
                    Label(
                        store.t("customTuning", "newButton", fallback: "New Custom Tuning"),
                        systemImage: "plus.circle.fill"
                    )
                    .font(.body.weight(.semibold))
                    .foregroundStyle(store.palette.accentBright)
                    .frame(minHeight: TonusMetrics.touchMin, alignment: .leading)
                }
                .buttonStyle(.plain)
                .disabled(store.customTunings.count >= TonusMetrics.customMaxSavedCount)
                .accessibilityIdentifier("custom-tuning-new-button")
            }

            if store.customTunings.isEmpty {
                Section {
                    VStack(spacing: TonusMetrics.spaceSM) {
                        Image(systemName: "slider.horizontal.3")
                            .font(.largeTitle)
                            .foregroundStyle(.tertiary)
                        Text(store.t("customTuning", "emptyTitle", fallback: "No Custom Tunings Yet"))
                            .font(.headline)
                        Text(store.t("customTuning", "emptyDesc", fallback: "Create a custom tuning with 1–12 strings, or customize any built-in preset."))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, TonusMetrics.spaceXXL)
                }
            } else {
                Section {
                    ForEach(store.customTunings) { preset in
                        TuningCatalogRow(
                            preset: preset,
                            title: store.localizedPresetName(preset),
                            subtitle: "\(store.localizedInstrumentName(preset.instrument)) · \(String(format: store.t("customTuning", "stringCountValue", fallback: "%d strings"), preset.stringCount))",
                            palette: store.palette,
                            isSelected: preset.id == store.selectedPresetId,
                            customizeLabel: store.t("customTuning", "editTitle", fallback: "Edit"),
                            onSelect: { onSelectAndClose(preset) },
                            onCustomize: {
                                onOpenEditor(CustomTuningRoute(id: UUID().uuidString, sourcePresetId: preset.id, editingExisting: true))
                            }
                        )
                        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                            Button(role: .destructive) {
                                deleteCandidate = preset
                            } label: {
                                Label(store.t("customTuning", "delete", fallback: "Delete"), systemImage: "trash")
                            }
                            Button {
                                _ = store.duplicatePresetToCustom(presetId: preset.id, select: false)
                            } label: {
                                Label(store.t("customTuning", "duplicate", fallback: "Duplicate"), systemImage: "plus.square.on.square")
                            }
                        }
                        .contextMenu {
                            Button {
                                onOpenEditor(CustomTuningRoute(id: UUID().uuidString, sourcePresetId: preset.id, editingExisting: true))
                            } label: {
                                Label(store.t("customTuning", "editTitle", fallback: "Edit"), systemImage: "pencil")
                            }
                            Button {
                                _ = store.duplicatePresetToCustom(presetId: preset.id, select: false)
                            } label: {
                                Label(store.t("customTuning", "duplicate", fallback: "Duplicate"), systemImage: "plus.square.on.square")
                            }
                            Divider() // faber-allow: semantic-separator
                            Button(role: .destructive) {
                                deleteCandidate = preset
                            } label: {
                                Label(store.t("customTuning", "delete", fallback: "Delete"), systemImage: "trash")
                            }
                        }
                    }
                }
            }
        }
        .listStyle(.inset)
        .navigationTitle(store.t("instruments", "custom", fallback: "Custom tuning"))
        .alert(
            store.t("customTuning", "deleteConfirmTitle", fallback: "Delete Custom Tuning?"),
            isPresented: Binding(
                get: { deleteCandidate != nil },
                set: { if !$0 { deleteCandidate = nil } }
            ),
            presenting: deleteCandidate
        ) { target in
            Button(store.t("customTuning", "delete", fallback: "Delete"), role: .destructive) {
                store.deleteCustomTuning(id: target.id)
                deleteCandidate = nil
            }
            Button(store.t("customTuning", "cancel", fallback: "Cancel"), role: .cancel) {
                deleteCandidate = nil
            }
        } message: { target in
            Text(String(format: store.t("customTuning", "deleteConfirmMessage", fallback: "Remove \"%@\" from your custom tunings?"), target.name.en))
        }
    }
}

private struct TuningCatalogRow: View {
    let preset: TuningPresetModel
    let title: String
    let subtitle: String?
    let palette: TonusPalette
    let isSelected: Bool
    let customizeLabel: String
    let onSelect: () -> Void
    let onCustomize: (() -> Void)?

    var body: some View {
        HStack(alignment: .center, spacing: TonusMetrics.spaceSM) {
            Button(action: onSelect) {
                VStack(alignment: .leading, spacing: TonusMetrics.spaceXS) {
                    HStack(spacing: TonusMetrics.spaceSM) {
                        VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                            Text(title)
                                .font(.body.weight(.semibold))
                                .foregroundStyle(.primary)
                                .lineLimit(1)
                            if let subtitle {
                                Text(subtitle)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                        }
                        Spacer(minLength: TonusMetrics.spaceXS)
                        if isSelected {
                            Image(systemName: "checkmark")
                                .font(.caption.weight(.bold))
                                .foregroundStyle(palette.accentBright)
                        }
                    }

                    if !preset.strings.isEmpty {
                        TuningNoteChipsStrip(preset: preset, palette: palette, isSelected: isSelected)
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(isSelected ? .isSelected : [])
            .accessibilityIdentifier("tuning-preset-\(preset.id)")

            if let onCustomize {
                Button(action: onCustomize) {
                    Image(systemName: preset.isCustomPreset ? "pencil" : "slider.horizontal.3")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: TonusMetrics.customNoteButtonSize, height: TonusMetrics.customNoteButtonSize)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(customizeLabel)
                .accessibilityLabel(customizeLabel)
                .accessibilityIdentifier("tuning-customize-\(preset.id)")
            }
        }
        .padding(.vertical, TonusMetrics.spaceXXS)
    }
}

private struct TuningNoteChipsStrip: View {
    let preset: TuningPresetModel
    let palette: TonusPalette
    let isSelected: Bool

    var body: some View {
        let courses = preset.pairedCourses
            ? TuningCatalogHelper.groupedCourses(for: preset.strings)
            : preset.strings.enumerated().map { [($0.offset, $0.element)] }
        TonusFlowLayout(
            spacing: TonusMetrics.spaceXS,
            lineSpacing: TonusMetrics.spaceXS,
            alignment: .leading
        ) {
            ForEach(Array(courses.enumerated()), id: \.offset) { _, group in
                if group.count == 2 {
                    HStack(spacing: TonusMetrics.tuningCourseChipSpacing) {
                        Text(group[0].string.noteOctaveText)
                        Text(verbatim: "|")
                            .foregroundStyle(.tertiary)
                        Text(group[1].string.noteOctaveText)
                    }
                    .font(.system(size: TonusMetrics.tuningChipFontSize, weight: .semibold, design: .monospaced))
                    .foregroundStyle(isSelected ? palette.accentBright : .secondary)
                    .padding(.horizontal, TonusMetrics.tuningCoursePillPadH)
                    .frame(minHeight: TonusMetrics.tuningChipHeight)
                    .background(
                        RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous)
                            .fill(isSelected ? palette.accentSoft : TonusSemanticColor.wellBackground)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous)
                            .strokeBorder(isSelected ? palette.accentBright.opacity(TonusMetrics.opacityMedium) : TonusSemanticColor.separator.opacity(0.65), lineWidth: TonusMetrics.hairline)
                    )
                } else if let single = group.first?.string {
                    Text(single.noteOctaveText)
                        .font(.system(size: TonusMetrics.tuningChipFontSize, weight: .semibold, design: .monospaced))
                        .foregroundStyle(isSelected ? palette.accentBright : .secondary)
                        .frame(minWidth: TonusMetrics.tuningChipMinWidth, minHeight: TonusMetrics.tuningChipHeight)
                        .padding(.horizontal, TonusMetrics.spaceXS)
                        .background(
                            RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous)
                                .fill(isSelected ? palette.accentSoft : TonusSemanticColor.wellBackground)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous)
                                .strokeBorder(isSelected ? palette.accentBright.opacity(TonusMetrics.opacityMedium) : TonusSemanticColor.separator.opacity(0.65), lineWidth: TonusMetrics.hairline)
                        )
                }
            }
        }
    }
}

private struct CustomTuningEditorView: View {
    let store: TonusStore
    let sourcePreset: TuningPresetModel?
    let editingExisting: Bool
    let onSaved: (Bool) -> Void
    let onDeleted: () -> Void

    @State private var draft = CustomTuningDraft()
    @State private var errorMessage: String?
    @State private var confirmDelete = false
    @State private var initialized = false
    @State private var lastInstrument: String?

    private var canPair: Bool {
        TuningCatalogHelper.supportsPairedCourses(stringCount: draft.midis.count)
    }

    var body: some View {
        Form {
            Section {
                TextField(
                    store.t("customTuning", "nameLabel", fallback: "Name"),
                    text: $draft.name,
                    prompt: Text(store.t("customTuning", "namePlaceholder", fallback: "e.g. Open Dsus4"))
                )
                .accessibilityIdentifier("custom-tuning-name-field")

                Picker(store.t("customTuning", "instrumentLabel", fallback: "Instrument"), selection: $draft.instrument) {
                    ForEach(TuningCatalogHelper.editableInstruments, id: \.self) { inst in
                        Text(store.localizedInstrumentName(inst)).tag(inst)
                    }
                }
                .onChange(of: draft.instrument) { _, newInst in
                    defer { lastInstrument = newInst }
                    guard initialized, let prev = lastInstrument, prev != newInst, !editingExisting else { return }
                    let defaults = TuningCatalogHelper.defaultMidis(forInstrument: newInst, count: draft.midis.count)
                    draft.midis = defaults
                }

                Stepper(
                    value: Binding(
                        get: { draft.midis.count },
                        set: { next in
                            draft.midis = TuningCatalogHelper.resizedMidis(draft.midis, to: next)
                            if !TuningCatalogHelper.supportsPairedCourses(stringCount: next) {
                                draft.pairedCourses = false
                            }
                        }
                    ),
                    in: TonusMetrics.customMinStrings...TonusMetrics.customMaxStrings
                ) {
                    HStack {
                        Text(store.t("customTuning", "stringsLabel", fallback: "Strings"))
                        Spacer()
                        Text(verbatim: String(format: store.t("customTuning", "stringCountValue", fallback: "%d strings"), draft.midis.count))
                            .foregroundStyle(.secondary)
                            .monospacedDigit()
                    }
                }

                if canPair {
                    Toggle(isOn: $draft.pairedCourses) {
                        VStack(alignment: .leading, spacing: TonusMetrics.spaceXXS) {
                            Text(store.t("customTuning", "pairedCourses", fallback: "Paired Courses"))
                            Text(store.t("customTuning", "pairedCoursesDesc", fallback: "Group adjacent strings into 2-string courses"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
            }

            if let errorMessage {
                Section {
                    Text(errorMessage)
                        .font(.callout)
                        .foregroundStyle(store.palette.flatIndicator)
                }
            }

            Section(store.t("customTuning", "stringsLabel", fallback: "Strings")) {
                ForEach(draft.midis.indices, id: \.self) { idx in
                    stringRow(index: idx)
                }
            }

            if editingExisting, draft.id != nil {
                Section {
                    Button {
                        if let existingId = draft.id {
                            let res = store.duplicatePresetToCustom(presetId: existingId, select: false)
                            if let err = res.error {
                                errorMessage = err
                            } else {
                                onSaved(false)
                            }
                        }
                    } label: {
                        Label(store.t("customTuning", "duplicate", fallback: "Duplicate"), systemImage: "plus.square.on.square")
                    }
                    Button(role: .destructive) {
                        confirmDelete = true
                    } label: {
                        Label(store.t("customTuning", "delete", fallback: "Delete"), systemImage: "trash")
                    }
                }
            }
        }
        .formStyle(.grouped)
        .navigationTitle(
            editingExisting
                ? store.t("customTuning", "editTitle", fallback: "Edit Custom Tuning")
                : store.t("customTuning", "newTitle", fallback: "New Custom Tuning")
        )
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button(store.t("customTuning", "saveAndTune", fallback: "Save & Tune")) {
                    save(select: true)
                }
                .keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("custom-tuning-save-button")
            }
        }
        .alert(
            store.t("customTuning", "deleteConfirmTitle", fallback: "Delete Custom Tuning?"),
            isPresented: $confirmDelete
        ) {
            Button(store.t("customTuning", "delete", fallback: "Delete"), role: .destructive) {
                if let id = draft.id {
                    store.deleteCustomTuning(id: id)
                }
                onDeleted()
            }
            Button(store.t("customTuning", "cancel", fallback: "Cancel"), role: .cancel) {}
        } message: {
            Text(String(format: store.t("customTuning", "deleteConfirmMessage", fallback: "Remove \"%@\" from your custom tunings?"), draft.name))
        }
        .onAppear {
            guard !initialized else { return }
            if let sourcePreset {
                draft = CustomTuningDraft.fromPreset(sourcePreset, keepId: editingExisting)
            } else {
                draft = CustomTuningDraft()
            }
            lastInstrument = draft.instrument
            initialized = true
        }
    }

    private func stringRow(index idx: Int) -> some View {
        let midi = draft.midis[idx]
        let isFlat = draft.accidentalContext == "flats"
        let noteText = TuningCatalogHelper.noteDisplay(
            midi: midi,
            accidentalPref: isFlat ? .flats : .sharps,
            isFlat: isFlat
        )
        let stringNum = draft.midis.count - idx
        let rowCaption: String = {
            if draft.pairedCourses && canPair {
                let course = (draft.midis.count / 2) - (idx / 2)
                let member = idx.isMultiple(of: 2)
                    ? store.t("customTuning", "courseMemberA", fallback: "Primary")
                    : store.t("customTuning", "courseMemberB", fallback: "Partner")
                return String(format: store.t("tuningPicker", "courseProgress", fallback: "Course %d · %@"), course, member)
            }
            return String(format: store.t("customTuning", "stringRowLabel", fallback: "String %d"), stringNum)
        }()

        return HStack(spacing: TonusMetrics.spaceSM) {
            Text(rowCaption)
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)

            Button {
                draft.midis[idx] = max(Int32(TonusMetrics.customMinMidi), midi - 1)
            } label: {
                Image(systemName: "minus.circle")
                    .font(.body)
                    .frame(width: TonusMetrics.customNoteButtonSize, height: TonusMetrics.customNoteButtonSize)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(midi <= Int32(TonusMetrics.customMinMidi))
            .help(store.t("customTuning", "noteDown", fallback: "Lower semitone"))
            .accessibilityLabel(store.t("customTuning", "noteDown", fallback: "Lower semitone"))

            Text(noteText)
                .font(.subheadline.weight(.bold).monospaced())
                .frame(minWidth: TonusMetrics.customNoteBadgeMinWidth)
                .padding(.vertical, TonusMetrics.spaceXXS)
                .background(
                    RoundedRectangle(cornerRadius: TonusMetrics.radiusXS, style: .continuous)
                        .fill(TonusSemanticColor.wellBackground)
                )

            Button {
                draft.midis[idx] = min(Int32(TonusMetrics.customMaxMidi), midi + 1)
            } label: {
                Image(systemName: "plus.circle")
                    .font(.body)
                    .frame(width: TonusMetrics.customNoteButtonSize, height: TonusMetrics.customNoteButtonSize)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(midi >= Int32(TonusMetrics.customMaxMidi))
            .help(store.t("customTuning", "noteUp", fallback: "Raise semitone"))
            .accessibilityLabel(store.t("customTuning", "noteUp", fallback: "Raise semitone"))

            Button {
                store.playReferenceTone(midi: midi)
            } label: {
                Image(systemName: "speaker.wave.2")
                    .font(.subheadline)
                    .foregroundStyle(store.palette.accentBright)
                    .frame(width: TonusMetrics.customNoteButtonSize, height: TonusMetrics.customNoteButtonSize)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(store.t("customTuning", "playTone", fallback: "Play Reference Tone"))
            .accessibilityLabel(store.t("customTuning", "playTone", fallback: "Play Reference Tone"))
        }
        .frame(minHeight: TonusMetrics.customStringRowMinHeight)
    }

    private func save(select: Bool) {
        let res = store.saveCustomTuning(
            id: editingExisting ? draft.id : nil,
            name: draft.name,
            instrument: draft.instrument,
            midis: draft.midis,
            pairedCourses: draft.pairedCourses,
            accidentalContext: draft.accidentalContext,
            select: select
        )
        if let err = res.error {
            errorMessage = err
        } else {
            errorMessage = nil
            onSaved(select)
        }
    }
}
